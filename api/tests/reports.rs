use super::*;

const REPORTS: &str = "/api/v1/agent/tasks";
const POLICY: &str = "/api/v1/admin/permissions";
const ACTION: &str = "agent.discussion-report";

#[tokio::test]
async fn workspace_task_discovery_requires_opt_in_and_consistent_flags() {
    let app = Application::new(defaults(), &Settings::new())
        .await
        .unwrap();
    for url in ["/api/nyxid/openapi.json", "/api/openapi.json"] {
        let doc = expect(&app, M::GET, url, &HeaderMap::new(), Value::Null, 200).await;
        assert!(doc["paths"].get(REPORTS).is_none());
        assert!(doc["components"]["schemas"]
            .get("DiscussionReport")
            .is_none());
    }
    assert!(!app.actions.iter().any(|action| action.id == ACTION));
    let mut settings = Settings::new();
    settings.insert("NYXID_ORG_ID".into(), "org".into());
    let mut enabled = defaults();
    enabled["modules"] = json!({"tasks":true});
    let reports = Application::new(enabled, &settings).await.unwrap();
    let registered = |app: &App| {
        app.actions
            .iter()
            .map(|action| action.id)
            .collect::<Vec<_>>()
    };
    let mut expected = registered(&app);
    expected.push(ACTION);
    assert_eq!(registered(&reports), expected);
    for method in [M::GET, M::POST] {
        expect(&app, method, REPORTS, &HeaderMap::new(), json!({}), 404).await;
    }
    for flags in [
        json!({"tasks":true}),
        json!({"costs":true}),
        json!({"tasks":false,"approvals":true}),
    ] {
        let mut config = defaults();
        config["modules"] = flags;
        assert!(Application::new(config, &Settings::new()).await.is_err());
    }
}

const SERVICE_SUBJECT: &str = "2e8fd33f-d76d-46ef-86bb-fe79b7b598c5";
const SERVICE_SCOPE: &str = "fixture:agent.discussion-report";
const ISSUER: &str = "https://id.example";

// The same subject may own a browser grant and a forwarded credential. Keep
// their signed values distinct so the mock can identify either at UserInfo.
static PEOPLE: LazyLock<HashMap<String, &'static str>> = LazyLock::new(|| {
    ["alice", "bob", "carol", "dave", "org", SERVICE_SUBJECT]
        .into_iter()
        .flat_map(|subject| {
            [
                (format!("Bearer {}", super::grant(ISSUER, subject)), subject),
                (forwarded(ISSUER, subject, "reports"), subject),
            ]
        })
        .collect()
});

fn bob_delegation(id: &str) -> String {
    static ISSUED: LazyLock<u64> = LazyLock::new(now);
    signed(&json!({"iss":ISSUER,"aud":ISSUER,"sub":"bob","iat":*ISSUED,
        "exp":*ISSUED+300,"jti":id,"token_type":"access","scope":"account:read",
        "act":{"sub":"studio"},"delegated":true,"delegation_origin":"service"}))
}

fn service(scope: &str, exp: u64) -> HeaderMap {
    let claims = json!({"iss": ISSUER, "aud": ISSUER, "sub": SERVICE_SUBJECT,
        "scope": scope, "exp": exp, "iat": exp-600, "jti":"service",
        "sa": true, "sgen":1, "token_type":"access"});
    let mut h = HeaderMap::new();
    h.insert(
        "authorization",
        format!("Bearer {}", signed(&claims)).parse().unwrap(),
    );
    h
}

static MACHINE: LazyLock<HeaderMap> = LazyLock::new(|| service(SERVICE_SCOPE, now() + 600));

struct Fixture {
    env: Settings,
    provider: MockServer,
}

impl Fixture {
    async fn new() -> Self {
        let provider = MockServer::start(
            Router::new()
                .route("/keys", get(jwks))
                .route(
                    "/oauth/userinfo",
                    get(|h: HeaderMap| async move {
                        if h["authorization"] == MACHINE["authorization"] {
                            Json(json!({"sub":SERVICE_SUBJECT, "permissions":["reports.read"]}))
                        } else {
                            let subject = PEOPLE[h["authorization"].to_str().unwrap()];
                            Json(json!({"sub":subject}))
                        }
                    }),
                )
                .route(
                    "/api/v1/users/me/authorization",
                    get(|h: HeaderMap| async move {
                        let active = h["authorization"]
                            == format!("Bearer {}", bob_delegation("delegated-bob"));
                        Json(json!({"id":"bob","is_active":active,"mfa_enabled":true,
                        "display_name_length":null,"avatar_url_length":null,"updated_at":"now"}))
                    }),
                )
                .route(
                    "/api/v1/orgs/org/authorization",
                    get(|h: HeaderMap| async move {
                        let token = h["authorization"].to_str().unwrap();
                        let role = match PEOPLE.get(token).copied() {
                            Some("alice" | "dave" | "org") => "admin",
                            Some("bob" | "carol") => "member",
                            Some(SERVICE_SUBJECT) => "viewer",
                            None if token
                                == format!("Bearer {}", bob_delegation("delegated-bob")) =>
                            {
                                "member"
                            }
                            _ => panic!("unexpected organization credential"),
                        };
                        org_authorization("org", role)
                    }),
                )
                .route(
                    "/api/v1/admin/service-accounts/{id}",
                    get(
                        |axum::extract::Path(id): axum::extract::Path<String>| async move {
                            service_account(&id, "org")
                        },
                    ),
                ),
        )
        .await;
        let mut env = settings();
        for (k, v) in [
            ("NYXID_SERVICE_ID", "service"),
            ("NYXID_JWT_ISSUER", "https://id.example"),
            ("NYXID_JWKS_URL", "https://id.example/keys"),
            ("NYXID_JWT_AUDIENCE", "portal"),
            ("NYXID_ORG_ID", "org"),
        ] {
            env.insert(k.into(), v.into());
        }
        env.insert(
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        );
        env.insert(
            "MONGODB_DATABASE".into(),
            format!("rust_reports_test_{}", ObjectId::new()),
        );
        Self { env, provider }
    }
    async fn replica(&self, approvals: bool, costs: bool) -> App {
        let mut config = defaults();
        config["modules"] = json!({"tasks":true,"approvals":approvals,"costs":costs});
        let mut app = Application::new(config, &self.env).await.unwrap();
        let state = Arc::get_mut(&mut app).unwrap();
        state
            .browser
            .as_ref()
            .unwrap()
            .provider
            .set(Provider {
                issuer: ISSUER.into(),
                authorization_endpoint: self.provider.url.join("authorize").unwrap(),
                token_endpoint: self.provider.url.join("token").unwrap(),
                jwks_uri: self.provider.url.join("keys").unwrap(),
                introspection_endpoint: None,
            })
            .ok()
            .unwrap();
        state.org_base = self.provider.url.clone();
        state
            .identity
            .test_key_url(self.provider.url.join("keys").unwrap());
        app
    }
}

async fn web(app: &App, subject: &str) -> HeaderMap {
    let exp = now() + 3600;
    let grant = ObjectId::new().to_hex();
    let encrypted = app.browser.as_ref().unwrap().seal(
        &format!("grant:{subject}:{grant}"),
        super::grant(ISSUER, subject),
        exp,
    );
    app.store.grants().await.unwrap().insert_one(doc!{
        "_id":&grant,"subject":subject,"ciphertext":encrypted,"expiresAt":DateTime::from_millis((exp*1000) as i64)
    }).await.unwrap();
    let mut h = browser(app, subject, Some(grant));
    h.insert("x-chrono-expected-subject", subject.parse().unwrap());
    h
}

fn proxy(subject: &str) -> HeaderMap {
    proxy_as(subject, "person")
}

fn proxy_as(subject: &str, kind: &str) -> HeaderMap {
    let claims = json!({"iss":ISSUER,"aud":"portal","sub":subject,"nyx_service_id":"service","principal_kind":kind,
        "iat":now(),"exp":now()+60,"jti":ObjectId::new().to_hex()});
    let mut h = HeaderMap::new();
    h.insert("x-nyxid-identity-token", signed(&claims).parse().unwrap());
    h.insert(
        "authorization",
        forwarded(ISSUER, subject, "reports").parse().unwrap(),
    );
    h
}

async fn grant(app: &App, admin: &HeaderMap, revision: i64, roles: Value, agents: Value) {
    let policy = expect(
        app,
        M::PUT,
        POLICY,
        admin,
        json!({"organizationId":"org","subject":"alice",
        "revision":revision,"action":ACTION,"roles":roles,"agentRoles":agents}),
        200,
    )
    .await;
    assert_eq!(policy["revision"], revision + 1);
}

fn submit(range: &str) -> Value {
    json!({"range":range,"requestId":ObjectId::new().to_hex()})
}
fn actions(receipt: &Value) -> String {
    format!(
        "{REPORTS}/{}/actions",
        receipt["task"]["id"].as_str().unwrap()
    )
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn workspace_browser_and_proxy_share_denials_approval_and_scoped_results() {
    let fixture = Fixture::new().await;
    let app = fixture.replica(true, true).await;
    let alice = web(&app, "alice").await;
    let bob = web(&app, "bob").await;
    let carol = web(&app, "carol").await;
    let doc = expect(
        &app,
        M::GET,
        "/api/nyxid/openapi.json",
        &HeaderMap::new(),
        Value::Null,
        200,
    )
    .await;
    for (path, method, operation) in [
        (REPORTS, "get", "listDiscussionReports"),
        (REPORTS, "post", "createDiscussionReport"),
        (
            "/api/v1/agent/tasks/{id}/actions",
            "post",
            "actOnDiscussionReport",
        ),
    ] {
        let op = &doc["paths"][path][method];
        assert_eq!(op["operationId"], operation);
        assert_eq!(op["security"], json!([{"NyxIDProxy":[]}]));
    }
    let request = submit("week");
    let mut wrong = proxy("bob");
    wrong.insert(
        "authorization",
        forwarded(ISSUER, "alice", "reports").parse().unwrap(),
    );
    let mut expired = bob.clone();
    expired.insert("cookie", "__Host-chrono-session=expired".parse().unwrap());
    expect(&app, M::POST, REPORTS, &expired, request.clone(), 409).await;
    expired.remove("x-chrono-expected-subject");
    for h in [wrong, expired, HeaderMap::new()] {
        expect(&app, M::POST, REPORTS, &h, request.clone(), 401).await;
    }
    for h in [bob.clone(), proxy("bob"), alice.clone()] {
        let (status, headers, error) = call(&app, M::POST, REPORTS, h, request.clone()).await;
        assert_eq!(status, 403);
        assert_eq!(error["error"], "forbidden");
        assert!(!headers["x-request-id"].is_empty());
    }
    assert_eq!(
        app.store
            .tasks()
            .await
            .unwrap()
            .count_documents(doc! {})
            .await
            .unwrap(),
        0
    );
    grant(
        &app,
        &alice,
        0,
        json!(["admin", "member"]),
        json!(["admin", "member"]),
    )
    .await;
    let mut stale = bob.clone();
    stale.insert("x-chrono-expected-subject", "carol".parse().unwrap());
    expect(&app, M::POST, REPORTS, &stale, request.clone(), 409).await;
    let mut unbound = proxy("org");
    unbound.remove("authorization");
    expect(&app, M::GET, REPORTS, &unbound, Value::Null, 403).await;
    let mut forged = bob.clone();
    forged.insert("origin", "https://elsewhere.example".parse().unwrap());
    expect(&app, M::POST, REPORTS, &forged, request.clone(), 403).await;
    // A forwarded organization identity can project an administrator role.
    // It cannot stand in for a second person.
    expect(&app, M::GET, REPORTS, &proxy("org"), Value::Null, 403).await;
    // A service principal cannot use an administrator's forwarded role.
    expect(
        &app,
        M::GET,
        REPORTS,
        &proxy_as("alice", "service_account"),
        Value::Null,
        403,
    )
    .await;
    let delegated = |principal: &str, token: &str| {
        let mut headers = proxy(principal);
        headers.remove("authorization");
        headers.insert(
            "x-nyxid-delegation-token",
            bob_delegation(token).parse().unwrap(),
        );
        headers
    };
    expect(
        &app,
        M::GET,
        REPORTS,
        &delegated("bob", "disabled"),
        Value::Null,
        401,
    )
    .await;
    expect(
        &app,
        M::GET,
        REPORTS,
        &delegated("alice", "delegated-bob"),
        Value::Null,
        401,
    )
    .await;
    expect(
        &app,
        M::GET,
        REPORTS,
        &delegated("bob", "delegated-bob"),
        Value::Null,
        200,
    )
    .await;
    let identity = proxy("bob");
    let created = expect(&app, M::POST, REPORTS, &identity, request.clone(), 201).await;
    assert_eq!(created["task"]["status"], "pending");
    assert_eq!(created["task"]["history"][0]["channel"], "proxy");
    assert_eq!(created["task"]["cost"]["estimate"]["externalUsd"], 0);
    assert!(created["task"]["cost"]["actual"].is_null());
    expect(&app, M::GET, REPORTS, &identity, Value::Null, 401).await;
    let replay = expect(&app, M::POST, REPORTS, &bob, request.clone(), 200).await;
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["task"], created["task"]);
    let mut conflict = request.clone();
    conflict["range"] = json!("all");
    assert_eq!(
        expect(&app, M::POST, REPORTS, &proxy("bob"), conflict, 409).await["error"],
        "request_id_conflict"
    );
    let path = actions(&created);
    for h in [bob.clone(), proxy("bob")] {
        expect(&app, M::POST, &path, &h, json!({"action":"approve"}), 403).await;
    }
    expect(&app, M::POST, &path, &bob, json!({"action":"run"}), 409).await;
    expect(&app, M::POST, &path, &carol, json!({"action":"run"}), 404).await;
    assert_eq!(
        expect(&app, M::GET, REPORTS, &carol, Value::Null, 200).await["items"],
        json!([])
    );
    let review = expect(&app, M::GET, REPORTS, &alice, Value::Null, 200).await;
    assert_eq!(
        review["items"][0]["permissions"],
        json!({"review":true,"run":false,"cancel":false})
    );
    expect(&app, M::POST, &path, &alice, json!({"action":"run"}), 403).await;
    let approved = expect(
        &app,
        M::POST,
        &path,
        &proxy("alice"),
        json!({"action":"approve"}),
        200,
    )
    .await;
    assert_eq!(approved["task"]["status"], "ready");
    assert_eq!(approved["task"]["permissions"]["run"], false);
    assert_eq!(
        expect(&app, M::GET, REPORTS, &alice, Value::Null, 200).await["items"],
        json!([])
    );
    // The same subject in another organization and older threads must not inflate totals.
    let today = DateTime::now();
    for (kind, owner, count, age) in [
        ("organization", "org", 0, 0),
        ("organization", "org", 4, 1),
        ("organization", "org", 3, 9),
        ("personal", "bob", 11, 0),
        ("organization", "other", 28, 0),
    ] {
        app.store
            .threads()
            .await
            .unwrap()
            .insert_one(doc! {"ownerType":kind,"ownerId":owner,"commentCount":count,
            "createdAt":DateTime::from_millis(today.timestamp_millis()-age*86_400_000),
            "body":"not-for-report","title":"not-for-report"})
            .await
            .unwrap();
    }
    let done = expect(&app, M::POST, &path, &bob, json!({"action":"run"}), 200).await;
    assert_eq!(done["task"]["status"], "succeeded");
    assert_eq!(
        done["task"]["result"],
        json!({"threads":2,"replies":4,"unanswered":1})
    );
    assert_eq!(
        done["task"]["cost"]["actual"],
        json!({"reports":1,"externalUsd":0})
    );
    assert!(!done.to_string().contains("not-for-report"));
    let list = expect(&app, M::GET, REPORTS, &proxy("bob"), Value::Null, 200).await;
    assert_eq!(list["items"], json!([done["task"]]));
    expect(
        &app,
        M::POST,
        &path,
        &proxy("bob"),
        json!({"action":"run"}),
        409,
    )
    .await;
    grant(&app, &alice, 1, json!([]), json!([])).await;
    for h in [bob, proxy("bob")] {
        expect(&app, M::GET, REPORTS, &h, Value::Null, 403).await;
    }
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn workspace_concurrent_retries_have_one_receipt_across_restarts_and_expiry() {
    let fixture = Fixture::new().await;
    let a = fixture.replica(false, false).await;
    let b = fixture.replica(false, false).await;
    let admin = web(&a, "alice").await;
    grant(&a, &admin, 0, json!(["admin"]), json!(["admin"])).await;
    for invalid in [
        json!({"range":"all","requestId":"short"}),
        json!({"range":"all","requestId":"FFFFFFFFFFFFFFFFFFFFFFFF"}),
    ] {
        expect(&a, M::POST, REPORTS, &admin, invalid, 400).await;
    }
    let mut extra = submit("month");
    extra["organizationId"] = json!("other");
    expect(&a, M::POST, REPORTS, &admin, extra, 422).await;
    let input = submit("month");
    let (first, other) = tokio::join!(
        call(&a, M::POST, REPORTS, admin.clone(), input.clone()),
        call(&b, M::POST, REPORTS, proxy("alice"), input.clone())
    );
    let (saved, replayed) = if first.0 == 201 {
        (first, other)
    } else {
        (other, first)
    };
    assert_eq!(saved.0, 201);
    assert_eq!(replayed.0, 200);
    assert_eq!(replayed.2["replayed"], true);
    assert_eq!(saved.2["task"], replayed.2["task"]);
    assert_eq!(
        saved.2["task"]["history"][0]["traceId"],
        saved.1["x-request-id"].to_str().unwrap()
    );
    assert_eq!(saved.2["task"]["status"], "ready");
    assert!(saved.2["task"].get("cost").is_none());
    let path = actions(&saved.2);
    let (first, other) = tokio::join!(
        call(&a, M::POST, &path, admin.clone(), json!({"action":"run"})),
        call(&b, M::POST, &path, proxy("alice"), json!({"action":"run"}))
    );
    let (success, conflict) = if first.0 == 200 {
        (first, other)
    } else {
        (other, first)
    };
    assert_eq!(success.0, 200);
    assert_eq!(conflict.0, 409);
    assert_eq!(success.2["task"]["history"].as_array().unwrap().len(), 2);
    assert_eq!(
        success.2["task"]["result"],
        json!({"threads":0,"replies":0,"unanswered":0})
    );
    assert!(success.2["task"].get("cost").is_none());
    drop(a);
    drop(b);
    let app = fixture.replica(false, false).await;
    let resumed = expect(&app, M::POST, REPORTS, &admin, input, 200).await;
    assert_eq!(resumed["task"], success.2["task"]);
    let store = app.store.tasks().await.unwrap();
    assert_eq!(store.count_documents(doc! {}).await.unwrap(), 1);
    store
        .update_one(
            doc! {},
            doc! {"$set":{"expiresAt":DateTime::from_millis(0)}},
        )
        .await
        .unwrap();
    assert_eq!(
        expect(&app, M::GET, REPORTS, &admin, Value::Null, 200).await["items"],
        json!([])
    );
    expect(&app, M::POST, &path, &admin, json!({"action":"run"}), 404).await;
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn workspace_approval_is_independent_revocable_and_cannot_be_bypassed_by_flag_changes() {
    let fixture = Fixture::new().await;
    let app = fixture.replica(true, true).await;
    let alice = web(&app, "alice").await;
    let dave = web(&app, "dave").await;
    grant(&app, &alice, 0, json!(["admin", "member"]), json!([])).await;
    expect(&app, M::GET, REPORTS, &proxy("alice"), Value::Null, 403).await;
    let request = expect(&app, M::POST, REPORTS, &alice, submit("all"), 201).await;
    let path = actions(&request);
    expect(
        &app,
        M::POST,
        &path,
        &alice,
        json!({"action":"approve"}),
        403,
    )
    .await;
    let without = fixture.replica(false, true).await;
    expect(
        &without,
        M::POST,
        &path,
        &alice,
        json!({"action":"run"}),
        409,
    )
    .await;
    expect(
        &without,
        M::POST,
        &path,
        &dave,
        json!({"action":"approve"}),
        404,
    )
    .await;
    let denied = expect(&app, M::POST, &path, &dave, json!({"action":"reject"}), 200).await;
    assert_eq!(denied["task"]["status"], "rejected");
    assert!(denied["task"]["cost"]["actual"].is_null());
    expect(&app, M::POST, &path, &alice, json!({"action":"run"}), 409).await;
    let ready = expect(&without, M::POST, REPORTS, &alice, submit("all"), 201).await;
    let path = actions(&ready);
    expect(&app, M::POST, &path, &alice, json!({"action":"run"}), 409).await;
    let cancelled = expect(
        &app,
        M::POST,
        &path,
        &alice,
        json!({"action":"cancel"}),
        200,
    )
    .await;
    assert_eq!(cancelled["task"]["status"], "cancelled");
    assert_eq!(cancelled["task"]["history"][1]["event"], "cancelled");
    expect(
        &without,
        M::POST,
        &path,
        &alice,
        json!({"action":"run"}),
        409,
    )
    .await;
    let pending = expect(&app, M::POST, REPORTS, &alice, submit("week"), 201).await;
    let path = actions(&pending);
    let (accept, cancel) = tokio::join!(
        call(
            &app,
            M::POST,
            &path,
            dave.clone(),
            json!({"action":"approve"})
        ),
        call(
            &app,
            M::POST,
            &path,
            alice.clone(),
            json!({"action":"cancel"})
        )
    );
    assert!(accept.0 == 200 || cancel.0 == 200);
    let list = expect(&app, M::GET, REPORTS, &alice, Value::Null, 200).await;
    let final_row = &list["items"][0];
    assert!(final_row["status"] == "ready" || final_row["status"] == "cancelled");
    if cancel.0 == 200 {
        assert_eq!(final_row["status"], "cancelled");
    }
    if final_row["status"] == "ready" {
        assert_eq!(final_row["history"][1]["event"], "approved");
    }
    let before = expect(&without, M::POST, REPORTS, &alice, submit("all"), 201).await;
    grant(&app, &alice, 1, json!([]), json!(["admin"])).await;
    expect(
        &without,
        M::POST,
        &actions(&before),
        &alice,
        json!({"action":"run"}),
        403,
    )
    .await;
    expect(&without, M::GET, REPORTS, &proxy("alice"), Value::Null, 200).await;
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn workspace_failed_report_and_pagination_preserve_scope_without_charging() {
    let fixture = Fixture::new().await;
    let app = fixture.replica(false, true).await;
    let admin = web(&app, "alice").await;
    grant(
        &app,
        &admin,
        0,
        json!(["admin", "member"]),
        json!(["member"]),
    )
    .await;
    // Storage corruption must not silently widen the query to another window.
    let invalid = expect(&app, M::POST, REPORTS, &admin, submit("week"), 201).await;
    let tasks = app.store.tasks().await.unwrap();
    tasks
        .update_one(
            doc! {"requestId":invalid["task"]["requestId"].as_str().unwrap()},
            doc! {"$set":{"range":"unknown"}},
        )
        .await
        .unwrap();
    let broken = expect(
        &app,
        M::POST,
        &actions(&invalid),
        &admin,
        json!({"action":"run"}),
        500,
    )
    .await;
    assert_eq!(broken["error"], "invalid_task");
    assert_eq!(
        tasks
            .count_documents(doc! {"status":"ready","result":{"$exists":false}})
            .await
            .unwrap(),
        1
    );
    tasks
        .delete_one(doc! {"requestId":invalid["task"]["requestId"].as_str().unwrap()})
        .await
        .unwrap();
    // Trigger a read failure in the aggregate while the receipt collection remains available.
    app.store
        .threads()
        .await
        .unwrap()
        .insert_one(doc! {"ownerType":"organization","ownerId":"org",
        "commentCount":"invalid number","createdAt":DateTime::now()})
        .await
        .unwrap();
    let input = submit("all");
    let request = expect(&app, M::POST, REPORTS, &admin, input.clone(), 201).await;
    let failed = expect(
        &app,
        M::POST,
        &actions(&request),
        &admin,
        json!({"action":"run"}),
        200,
    )
    .await;
    assert_eq!(failed["task"]["status"], "failed");
    assert_eq!(failed["task"]["history"][1]["event"], "failed");
    assert!(failed["task"]["cost"]["actual"].is_null());
    assert!(failed["task"]["result"].is_null());
    assert!(!failed.to_string().contains("invalid number"));
    let other = expect(&app, M::POST, REPORTS, &proxy("bob"), input, 201).await;
    assert_ne!(request["task"]["id"], other["task"]["id"]);
    for _ in 0..20 {
        expect(&app, M::POST, REPORTS, &admin, submit("all"), 201).await;
    }
    let first = expect(&app, M::GET, REPORTS, &admin, Value::Null, 200).await;
    assert_eq!(first["items"].as_array().unwrap().len(), 20);
    let next = format!("{REPORTS}?before={}", first["nextCursor"].as_str().unwrap());
    let last = expect(&app, M::GET, &next, &admin, Value::Null, 200).await;
    assert_eq!(last["items"], json!([failed["task"]]));
    assert!(last["nextCursor"].is_null());
    expect(
        &app,
        M::GET,
        &format!("{REPORTS}?before=bad"),
        &admin,
        Value::Null,
        400,
    )
    .await;
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn workspace_service_account_needs_exact_scope_and_grant_and_cannot_review() {
    let fixture = Fixture::new().await;
    let app = fixture.replica(true, true).await;
    let admin = web(&app, "alice").await;
    let edit = |revision: i64, accounts: Value| {
        json!({
            "subject":"alice","organizationId":"org","revision":revision,"action":ACTION,
            "roles":["admin","viewer"],"agentRoles":["admin"],"serviceAccountSubjects":accounts,
            "proxyCondition":{"permissions":["reports.read"]},
        })
    };
    let machine = MACHINE.clone();
    let input = submit("week");
    expect(&app, M::POST, REPORTS, &machine, input.clone(), 403).await;
    expect(
        &app,
        M::PUT,
        POLICY,
        &admin,
        edit(0, json!([SERVICE_SUBJECT])),
        200,
    )
    .await;
    expect(
        &app,
        M::GET,
        REPORTS,
        &service(SERVICE_SCOPE, now() - 3600),
        Value::Null,
        401,
    )
    .await;
    expect(
        &app,
        M::GET,
        REPORTS,
        &service("fixture:discussion.create-thread", now() + 600),
        Value::Null,
        403,
    )
    .await;
    // A personal proxy without the required claim cannot use the browser grant.
    expect(&app, M::GET, REPORTS, &proxy("alice"), Value::Null, 403).await;
    let receipt = expect(&app, M::POST, REPORTS, &machine, input.clone(), 201).await;
    let path = actions(&receipt);
    assert_eq!(receipt["task"]["service"], true);
    assert_eq!(receipt["task"]["history"][0]["channel"], "service_account");
    expect(
        &app,
        M::POST,
        &path,
        &machine,
        json!({"action":"approve"}),
        403,
    )
    .await;
    // Even an identical subject string must not share ownership or the request key.
    let person = web(&app, SERVICE_SUBJECT).await;
    assert_eq!(
        expect(&app, M::GET, REPORTS, &person, Value::Null, 200).await["items"],
        json!([])
    );
    let separate = expect(&app, M::POST, REPORTS, &person, input, 201).await;
    assert_ne!(separate["task"]["id"], receipt["task"]["id"]);
    expect(
        &app,
        M::POST,
        &actions(&separate),
        &machine,
        json!({"action":"approve"}),
        404,
    )
    .await;
    expect(
        &app,
        M::POST,
        &path,
        &admin,
        json!({"action":"approve"}),
        200,
    )
    .await;
    expect(&app, M::POST, &path, &person, json!({"action":"run"}), 404).await;
    let done = expect(&app, M::POST, &path, &machine, json!({"action":"run"}), 200).await;
    assert_eq!(done["task"]["status"], "succeeded");
    assert_eq!(done["task"]["history"][2]["actor"], SERVICE_SUBJECT);
    assert_eq!(done["task"]["history"][1]["actor"], "alice");
    expect(&app, M::PUT, POLICY, &admin, edit(1, json!([])), 200).await;
    expect(&app, M::GET, REPORTS, &machine, Value::Null, 403).await;
    app.store.db.drop().await.unwrap();
}
