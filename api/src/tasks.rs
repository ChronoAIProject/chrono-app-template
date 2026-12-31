//! On-demand, read-only organization reports. No worker or model is started.
//! A request and its receipt share one journaled document. A retry cannot
//! create another report, and competing actions compare the same stored state.
use super::*;
use access_policy::{TaskAction, TaskDecision, TaskRights};
use axum::{
    extract::{Path, Query},
    http::Method,
};
use futures_util::TryStreamExt;
use mongodb::{
    bson::{doc, oid::ObjectId, DateTime, Document},
    options::ReturnDocument,
};
use serde::Deserialize;

const BAD_DATA: ApiError = ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid_task");
const STALE: ApiError = ApiError(StatusCode::CONFLICT, "task_conflict");
const DAY_MS: i64 = 86_400_000;
const LIMIT: usize = 20;

// verus-boundary 93f3a362743187f58fb488d5f39d71657f961085ca65e2143d0fab448ef7065b Registers the enabled task routes and limits the size of JSON requests.
pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/v1/agent/tasks", get(list).post(create))
        .route("/api/v1/agent/tasks/{id}/actions", post(act))
        .layer(axum::extract::DefaultBodyLimit::max(2048))
}

struct Access<'a> {
    org: &'a str,
    who: auth::Actor,
    service: bool,
    reviewer: bool,
    approvals: bool,
    costs: bool,
}

// verus-boundary 496cb2b0d028b86891cdf412eb26fbb581ff0b1147962a9294da7cf6a4f323f8 Verifies channel credentials, tenant membership and registered action grants via action_actor, task_identity, allowed and task_reviewer.
async fn authorize<'a>(app: &'a App, headers: &HeaderMap, method: &Method) -> Result<Access<'a>> {
    let settings = app.config.modules.as_ref().ok_or(MISSING)?;
    let org = app.organization_id.as_deref().ok_or(DENIED)?;
    let action = &permissions::DISCUSSION_REPORT;
    let who = auth::action_actor(app, headers, method, Some(action))
        .await?
        .ok_or(LOGIN)?;
    let service = who.kind == "service_account";
    if !access_policy::task_identity(
        who.kind == "proxy",
        headers.contains_key("authorization") || headers.contains_key("x-nyxid-delegation-token"),
        who.permission_claims
            .as_ref()
            .is_some_and(|claims| claims.service_account),
        who.user.subject == org,
    ) {
        return Err(DENIED);
    }
    let (granted, admin) = if service {
        (
            permissions::service_account_allowed(app, &who, org, action).await?,
            false,
        )
    } else {
        let role = who.role(app, org).await?.ok_or(DENIED)?;
        let granted = permissions::allowed(
            app,
            org,
            who.organization_principal(&role),
            action,
            who.permission_claims.as_ref(),
        )
        .await?;
        (granted, role == "admin")
    };
    if !granted {
        return Err(DENIED);
    }
    Ok(Access {
        org,
        who,
        service,
        reviewer: access_policy::task_reviewer(settings.approvals, admin, service),
        approvals: settings.approvals,
        costs: settings.costs,
    })
}

// verus-boundary 67a952d3194440c0a723ef558f323a4a2884d3a6fe151c49b324b624e83ad030 Constructs the principal selector and the restricted pending-review queue from verified task_reviewer and the authenticated subject.
fn visible(access: &Access<'_>) -> Document {
    let owner = doc! {"owner":&access.who.user.subject,"service":access.service};
    let mut filter = if access.reviewer {
        doc! {"$or":[owner,{"status":"pending","requiresApproval":true}]}
    } else {
        owner
    };
    filter.insert("org", access.org);
    filter.insert("expiresAt", doc! {"$gt":DateTime::now()});
    filter
}

// verus-boundary d731f67055e8570a6f942619b070cb5797c5d888006b36dfd2f49742e844dce9 Decodes the persisted task owner and state and delegates all action eligibility to task_owner and task_rights.
fn rights(access: &Access<'_>, row: &Document) -> Result<(bool, TaskRights)> {
    let owner = access_policy::task_owner(
        row.get_str("owner").map_err(|_| BAD_DATA)? == access.who.user.subject,
        row.get_bool("service").map_err(|_| BAD_DATA)? == access.service,
    );
    let status = row.get_str("status").map_err(|_| BAD_DATA)?;
    Ok((
        owner,
        access_policy::task_rights(
            owner,
            access.reviewer,
            status == "pending",
            status == "ready",
            row.get_bool("requiresApproval").map_err(|_| BAD_DATA)?,
            access.approvals,
            row.get_bool("approved").map_err(|_| BAD_DATA)?,
        ),
    ))
}

// verus-boundary 12f06cc467e0365d24712160b4448e15c1ca56e81e9927b892dc79a4937dd04d Packages the middleware trace ID, server time and authenticated actor for the bounded task history.
fn event(access: &Access<'_>, name: &str, at: DateTime) -> Result<Document> {
    Ok(
        doc! {"event":name, "channel":access.who.kind, "actor":&access.who.user.subject,
        "at":at.try_to_rfc3339_string().map_err(|_| BAD_DATA)?,
        "traceId":http_request_id().try_with(Clone::clone).map_err(|_| BAD_DATA)?},
    )
}

// verus-boundary a0b88a54998090a921bb3f4d7b1e1db1e4fd15992f961d721fbf37219b65be92 Encodes the explicit public receipt fields, verified rights and task_cost projection. Only a completed aggregate has actual usage.
fn view(access: &Access<'_>, row: Document) -> Result<Value> {
    let (mine, allowed) = rights(access, &row)?;
    let status = row.get_str("status").map_err(|_| BAD_DATA)?;
    let mut receipt = json!({
        "id":row.get_object_id("_id").map_err(|_| BAD_DATA)?.to_hex(),
        "requestId":row.get_str("requestId").map_err(|_| BAD_DATA)?,
        "owner":row.get_str("owner").map_err(|_| BAD_DATA)?,
        "service":row.get_bool("service").map_err(|_| BAD_DATA)?,
        "mine":mine,
        "range":stored_range(&row)?,
        "status":status,
        "requiresApproval":row.get_bool("requiresApproval").map_err(|_| BAD_DATA)?,
        "expiresAt":row.get_datetime("expiresAt").map_err(|_| BAD_DATA)?.try_to_rfc3339_string().map_err(|_| BAD_DATA)?,
        "history":row.get_array("history").map_err(|_| BAD_DATA)?,
        "permissions":{"review":allowed.review, "cancel":allowed.cancel, "run":allowed.run},
        "result":row.get_document("result").ok(),
    });
    if let Some(completed) = runtime_policy::task_cost(access.costs, status == "succeeded") {
        receipt["cost"] = json!({
            "estimate":{"reports":1,"externalUsd":0},
            "actual":completed.then(|| json!({"reports":1,"externalUsd":0})),
        });
    }
    Ok(receipt)
}

// verus-boundary d951429a766edb8dec239d3be17af4daa360638135298c91c91249e86dccc750 Applies the canonical_discussion_id byte grammar to a MongoDB ObjectId and parses it.
fn id(raw: &str) -> Result<ObjectId> {
    if !access_policy::canonical_discussion_id(raw.as_bytes()) {
        return Err(invalid("invalid_id"));
    }
    ObjectId::parse_str(raw).map_err(|_| invalid("invalid_id"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    before: Option<String>,
}

// verus-boundary e0730f232a582df7ed71d59e9481c3ccf967879f1ac42c84ca5b4916f18dbca8 Reads the authorized tasks using a descending ObjectId cursor and the verified retain_page continuation.
async fn list(
    State(app): State<App>,
    h: HeaderMap,
    Query(page): Query<Page>,
) -> Result<Json<Value>> {
    let access = authorize(&app, &h, &Method::GET).await?;
    let mut filter = visible(&access);
    if let Some(before) = page.before {
        filter.insert("_id", doc! {"$lt":id(&before)?});
    }
    let mut rows: Vec<Document> = app
        .store
        .tasks()
        .await?
        .find(filter)
        .sort(doc! {"_id":-1})
        .limit(LIMIT as i64 + 1)
        .await?
        .try_collect()
        .await?;
    let next = pagination::retain_page(&mut rows, LIMIT);
    let items = rows
        .into_iter()
        .map(|row| view(&access, row))
        .collect::<Result<Vec<_>>>()?;
    Ok(Json(
        json!({"organizationId":access.org, "approvals":access.approvals,
        "costs":access.costs, "nextCursor":next.map(|i|&items[i]["id"]), "items":items}),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Submission {
    request_id: String,
    range: Range,
}

#[derive(Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum Range {
    Week,
    Month,
    All,
}

// verus-boundary 226921b0a292c46502fc5cc60dfa50d9dd24f4230e1074696d36128d548c7903 Decodes the stored BSON string with the same closed range type as an incoming submission.
fn stored_range(row: &Document) -> Result<Range> {
    Range::deserialize(json!(row.get_str("range").map_err(|_| BAD_DATA)?)).map_err(|_| BAD_DATA)
}

// verus-boundary 4ddea23d9255a7136ad13725d50e7c67cc263d95d654c0b0522ce10d623e7137 Inserts a journaled request for the authenticated principal. On duplicate key, re-reads that principal's record and validates task_replay.
async fn create(
    State(app): State<App>,
    h: HeaderMap,
    Json(input): Json<Submission>,
) -> Result<(StatusCode, Json<Value>)> {
    let access = authorize(&app, &h, &Method::POST).await?;
    id(&input.request_id)?;
    let range = match input.range {
        Range::Week => "week",
        Range::Month => "month",
        Range::All => "all",
    };
    let key = doc! {"org":access.org, "service":access.service, "owner":&access.who.user.subject, "requestId":&input.request_id};
    let now = DateTime::now();
    let mut row = key.clone();
    row.extend(doc! {
        "_id":ObjectId::new(), "range":range,
        "requiresApproval":access.approvals, "approved":false,
        "status":runtime_policy::initial_task_state(access.approvals),
        "expiresAt":DateTime::from_millis(now.timestamp_millis().saturating_add(30*DAY_MS)),
        "history":[event(&access,"created",now)?],
    });
    let tasks = app.store.tasks().await?;
    let (status, replayed) = match tasks.insert_one(&row).await {
        Ok(_) => (StatusCode::CREATED, false),
        Err(error) if store::duplicate_key(&error) => {
            row = tasks.find_one(key).await?.ok_or(STALE)?;
            if !runtime_policy::task_replay(
                row.get_str("range").ok() == Some(range),
                row.get_datetime("expiresAt").map_err(|_| BAD_DATA)? > &DateTime::now(),
            ) {
                return Err(ApiError(StatusCode::CONFLICT, "request_id_conflict"));
            }
            (StatusCode::OK, true)
        }
        Err(error) => return Err(error.into()),
    };
    Ok((
        status,
        Json(json!({"task":view(&access,row)?,"replayed":replayed})),
    ))
}

// verus-boundary f71df4ce23eb92ab0db6284c68a3ad5e250970482278cc172568979ef9f52835 Applies the verified report_days window at execution time and reads only counts from MongoDB for this deployment organization.
async fn report(app: &App, org: &str, range: Range) -> Result<Document> {
    let days =
        runtime_policy::report_days(matches!(range, Range::All), matches!(range, Range::Week));
    let mut selector = doc! {"ownerType":"organization","ownerId":org};
    if days > 0 {
        let from = DateTime::now()
            .timestamp_millis()
            .saturating_sub(days * DAY_MS);
        selector.insert("createdAt", doc! {"$gte":DateTime::from_millis(from)});
    }
    let result = app
        .store
        .threads()
        .await?
        .aggregate([
            doc! {"$match":selector},
            doc! {"$group":{"_id":null, "threads":{"$sum":1},
            "replies":{"$sum":{"$toLong":"$commentCount"}},
            "unanswered":{"$sum":{"$cond":[{"$eq":["$commentCount",0]},1,0]}}}},
            doc! {"$project":{"_id":0,"threads":1,"replies":1,"unanswered":1}},
        ])
        .max_time(Duration::from_secs(5))
        .await?
        .try_next()
        .await?;
    Ok(result.unwrap_or_else(|| doc! {"threads":0,"replies":0,"unanswered":0}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    action: String,
}

// verus-boundary 8d448d1b53719449977a59d7b09ec87c99bf5a82713906ca822adab3e012fa3a Decodes the requested action, checks task_decision against fresh grants and persists one compare-and-set transition with the request trace.
async fn act(
    State(app): State<App>,
    Path(raw): Path<String>,
    h: HeaderMap,
    Json(input): Json<Change>,
) -> Result<Json<Value>> {
    let access = authorize(&app, &h, &Method::POST).await?;
    let action = match input.action.as_str() {
        "approve" => TaskAction::Approve,
        "reject" => TaskAction::Reject,
        "cancel" => TaskAction::Cancel,
        "run" => TaskAction::Run,
        _ => return Err(invalid("invalid_action")),
    };
    let tasks = app.store.tasks().await?;
    let mut filter = visible(&access);
    filter.insert("_id", id(&raw)?);
    let row = tasks.find_one(filter.clone()).await?.ok_or(MISSING)?;
    let (owner, allowed) = rights(&access, &row)?;
    let mut set = Document::new();
    let (status, name) =
        match access_policy::task_decision(action, owner, access.reviewer, &allowed) {
            TaskDecision::Deny => return Err(DENIED),
            TaskDecision::Conflict => return Err(STALE),
            TaskDecision::Approve => {
                set.insert("approved", true);
                ("ready", "approved")
            }
            TaskDecision::Reject => ("rejected", "rejected"),
            TaskDecision::Cancel => ("cancelled", "cancelled"),
            TaskDecision::Execute => {
                let range = stored_range(&row)?;
                // An aggregate has no external effects. A race may compute twice,
                // but only one result and one usage receipt can be committed.
                match report(&app, access.org, range).await {
                    Ok(result) => {
                        set.insert("result", result);
                        ("succeeded", "succeeded")
                    }
                    Err(_) => ("failed", "failed"),
                }
            }
        };
    let now = DateTime::now();
    set.insert("status", status);
    filter.insert("status", row.get_str("status").map_err(|_| BAD_DATA)?);
    filter.insert("expiresAt", doc! {"$gt":now});
    let update = doc! {"$set":set,"$push":{"history":event(&access,name,now)?}};
    let saved = tasks
        .find_one_and_update(filter, update)
        .return_document(ReturnDocument::After)
        .await?
        .ok_or(STALE)?;
    Ok(Json(json!({"task":view(&access,saved)?,"replayed":false})))
}
