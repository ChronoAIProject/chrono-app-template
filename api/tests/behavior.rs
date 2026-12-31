use super::*;
use aws_lc_rs::{
    encoding::{AsDer, Pkcs8V1Der},
    rsa::{KeyPair, KeySize},
};
use axum::{
    body::{to_bytes, Body},
    http::Request,
    routing::get,
    Form,
};
use mongodb::bson::oid::ObjectId;
use ring::digest;
use std::sync::{LazyLock, Mutex};
use tower::ServiceExt;

#[test]
fn pagination_preserves_the_prefix_and_selects_its_continuation() {
    let check = |input: &[u8], limit, expected: &[u8], cursor| {
        let mut rows = input.to_vec();
        assert_eq!(crate::pagination::retain_page(&mut rows, limit), cursor);
        assert_eq!(rows, expected);
    };
    check(&[], 2, &[], None);
    check(&[7, 3], 0, &[], None);
    check(&[7], 2, &[7], None);
    check(&[7, 3], 2, &[7, 3], None);
    check(&[7, 3, 9], 2, &[7, 3], Some(1));
    check(&[7, 3], 1, &[7], Some(0));
}

const ORIGIN: &str = "https://portal.example";
static SIGNER: LazyLock<jsonwebtoken::EncodingKey> = LazyLock::new(|| {
    let key = KeyPair::generate(KeySize::Rsa2048).unwrap();
    let der: Pkcs8V1Der<'_> = key.as_der().unwrap();
    let info = pkcs8::PrivateKeyInfoRef::try_from(der.as_ref()).unwrap();
    jsonwebtoken::EncodingKey::from_rsa_der(info.private_key.as_bytes())
});
fn signed(claims: &Value) -> String {
    signed_with_kid(claims, "test")
}
pub(crate) fn signed_with_kid(claims: &Value, kid: &str) -> String {
    let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
    header.kid = Some(kid.into());
    jsonwebtoken::encode(&header, claims, &SIGNER).unwrap()
}
pub(crate) fn access(issuer: &str, subject: &str, id: &str, client: Option<&str>) -> String {
    static ISSUED: LazyLock<u64> = LazyLock::new(now);
    let mut claims = json!({"iss":issuer,"aud":issuer,"sub":subject,"iat":*ISSUED,"exp":*ISSUED+3600,
        "jti":id,"token_type":"access","scope":"openid profile proxy"});
    if let Some(client) = client {
        claims["client_id"] = json!(client);
    }
    signed(&claims)
}

fn grant(issuer: &str, subject: &str) -> String {
    access(issuer, subject, "browser", Some("client"))
}

fn delegation(id: &str) -> String {
    static ISSUED: LazyLock<u64> = LazyLock::new(now);
    signed(
        &json!({"iss":"https://id.example","aud":"https://id.example","sub":"alice",
        "iat":*ISSUED,"exp":*ISSUED+300,"jti":id,"token_type":"access","scope":"account:read",
        "act":{"sub":"studio"},"delegated":true,"delegation_origin":"service"}),
    )
}

fn forwarded(issuer: &str, subject: &str, id: &str) -> String {
    let client = (id == "viewer-token").then_some("another-app");
    format!("Bearer {}", access(issuer, subject, id, client))
}

fn use_provider(state: &Application, url: &Url) {
    assert!(state
        .browser
        .as_ref()
        .unwrap()
        .provider
        .set(Provider {
            issuer: "https://issuer.example".into(),
            authorization_endpoint: url.join("authorize").unwrap(),
            token_endpoint: url.join("token").unwrap(),
            jwks_uri: url.join("keys").unwrap(),
            introspection_endpoint: None,
        })
        .is_ok());
}

fn org_authorization(id: &str, role: &str) -> Json<Value> {
    Json(
        json!({"id":id,"your_role":role,"member_count":2,"is_primary":false,
        "active_invite_count":0,"remote_credential_integrity_verification_opt_out":false,
        "created_at":"then","updated_at":"now"}),
    )
}

fn service_account(subject: &str, owner: &str) -> Json<Value> {
    Json(
        json!({"id":subject,"owner_id":owner,"purpose":"general","is_active":true,
        "catalog_scope_authorized":false,"platform_protected":false,"credential_generation":1,
        "curation_grant":null,"name":"worker","description":null,"client_id":"client",
        "secret_prefix":"fixture","allowed_scopes":"proxy","role_ids":[],"rate_limit_override":null,
        "created_by":"person","created_at":"then","updated_at":"now","last_authenticated_at":null}),
    )
}

fn settings() -> Settings {
    [
        ("PUBLIC_BASE_URL", ORIGIN),
        ("NYXID_OAUTH_CLIENT_ID", "client"),
        ("NYXID_OAUTH_CLIENT_SECRET", "test-client-secret"),
        ("NYXID_OAUTH_ENCRYPTION_KEY", &STANDARD.encode([7; 32])),
    ]
    .into_iter()
    .map(|(k, v)| (k.into(), v.into()))
    .collect()
}
fn defaults() -> Value {
    json!({"name":" Studio ","permissionNamespace":"fixture","layout":"focus","theme":"nyx"})
}
fn setup_connection() -> Value {
    serde_json::from_str(include_str!("fixtures/nyxid-key.json")).unwrap()
}
fn setup_catalog() -> Value {
    let mut entry: Value =
        serde_json::from_str(include_str!("fixtures/nyxid-catalog.json")).unwrap();
    entry["base_url"] = json!(ORIGIN);
    entry
}
fn organization_source() -> Value {
    json!({"type":"org","allowed":true,"avatar_url":null,"org_id":"org","org_name":"Organization","role":"admin"})
}
async fn call(
    app: &App,
    method: Method,
    path: &str,
    headers: HeaderMap,
    body: Value,
) -> (StatusCode, HeaderMap, Value) {
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    req.headers_mut().extend(headers);
    let (parts, body) = router(app.clone())
        .await
        .unwrap()
        .oneshot(req)
        .await
        .unwrap()
        .into_parts();
    let bytes = to_bytes(body, 8 << 20).await.unwrap();
    (
        parts.status,
        parts.headers,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}
async fn expect(
    app: &App,
    m: Method,
    path: &str,
    h: &HeaderMap,
    body: Value,
    status: u16,
) -> Value {
    let (s, _, value) = call(app, m, path, h.clone(), body).await;
    assert_eq!(s.as_u16(), status, "{path} {value}");
    value
}
use axum::http::Method;
use Method as M;
fn browser(a: &App, sub: &str, grant: Option<String>) -> HeaderMap {
    let b = a.browser.as_ref().unwrap();
    let s = Session {
        user: User {
            subject: sub.into(),
            name: None,
        },
        grant,
    };
    let mut h = HeaderMap::new();
    h.insert("origin", ORIGIN.parse().unwrap());
    h.insert(
        "cookie",
        format!(
            "__Host-chrono-session={}",
            b.seal("session", s, now() + 600)
        )
        .parse()
        .unwrap(),
    );
    h
}
async fn mongo_app() -> App {
    let uri =
        std::env::var("TEST_MONGODB_URI").expect("set TEST_MONGODB_URI for database acceptance");
    let mut e = settings();
    e.insert("MONGODB_URI".into(), uri);
    e.insert(
        "MONGODB_DATABASE".into(),
        format!("rust_api_test_{}", ObjectId::new()),
    );
    Application::new(defaults(), &e).await.unwrap()
}

#[tokio::test]
async fn nyxid_discovery_describes_proxy_calls() {
    let app = Application::new(defaults(), &Settings::new())
        .await
        .unwrap();
    let headers = HeaderMap::new();
    let doc = expect(
        &app,
        M::GET,
        "/api/nyxid/openapi.json",
        &headers,
        Value::Null,
        200,
    )
    .await;
    let paths = &doc["paths"];
    let policy = "/api/v1/admin/permissions";
    assert!(paths.get(policy).is_none());
    let full = expect(
        &app,
        M::GET,
        "/api/openapi.json",
        &headers,
        Value::Null,
        200,
    )
    .await;
    let conditions = full["components"]["schemas"]["ProxyCondition"]["oneOf"]
        .as_array()
        .unwrap();
    let exact = conditions
        .iter()
        .find(|schema| schema["properties"]["claim"].is_object())
        .unwrap();
    assert_eq!(exact["additionalProperties"], false);
    assert!(conditions
        .iter()
        .any(|schema| schema["$ref"] == "#/components/schemas/ClaimAlternatives"));
    assert!(conditions
        .iter()
        .any(|schema| schema["$ref"] == "#/components/schemas/ClaimPaths"));
    let paths_schema = &full["components"]["schemas"]["ClaimPaths"];
    assert_eq!(paths_schema["additionalProperties"], false);
    assert_eq!(paths_schema["required"], json!(["anyOf"]));
    let branches = &paths_schema["properties"]["anyOf"];
    assert_eq!(branches["minItems"], 1);
    assert_eq!(
        branches["items"]["$ref"],
        "#/components/schemas/ClaimAlternatives"
    );
    let alternatives = &full["components"]["schemas"]["ClaimAlternatives"];
    assert_eq!(alternatives["minProperties"], 1, "{alternatives}");
    assert!(alternatives.get("maxProperties").is_none());
    assert!(alternatives.get("required").is_none());
    assert_eq!(alternatives["additionalProperties"], false);
    let properties = alternatives["properties"].as_object().unwrap();
    assert_eq!(properties.len(), 3);
    for field in ["roles", "groups", "permissions"] {
        assert_eq!(properties[field]["type"], "array");
        assert_eq!(properties[field]["items"]["type"], "string");
        assert_eq!(properties[field]["minItems"], 1);
    }
    let options = format!("{policy}/claim-options");
    assert!(paths.get(&options).is_none());
    assert_eq!(
        full["paths"][&options]["get"]["security"],
        json!([{"BrowserSession":[]}])
    );
    for method in ["get", "put"] {
        assert_eq!(
            full["paths"][policy][method]["security"],
            json!([{"BrowserSession":[]}])
        );
    }
    assert_eq!(paths["/api/v1/me"]["get"]["operationId"], "getMyIdentity");
    assert_eq!(paths["/api/app"]["get"]["operationId"], "getAppConfig");
    let thread = &paths["/api/v1/threads/{threadId}"];
    assert_eq!(thread["get"]["operationId"], "getDiscussionThread");
    assert_eq!(thread["parameters"][0]["name"], "threadId");
    assert_eq!(thread["get"]["security"], json!([{}, {"NyxIDProxy": []}]));
    for (path, method) in [
        ("/api/v1/threads", "post"),
        ("/api/v1/threads/{threadId}", "patch"),
        ("/api/v1/threads/{threadId}/comments", "post"),
        ("/api/v1/threads/{threadId}/comments/{commentId}", "patch"),
    ] {
        assert_eq!(paths[path][method]["security"], json!([{"NyxIDProxy": []}]));

        let parameters = paths[path][method]["parameters"].as_array().unwrap();
        assert!(!parameters
            .iter()
            .any(|p| p["name"] == "Origin" && p["required"] == true));
    }
    assert!(thread.get("delete").is_none());
    let comments = "/api/v1/threads/{threadId}/comments/{commentId}";
    assert_eq!(
        paths[comments]["delete"]["security"],
        json!([{"NyxIDProxy": []}])
    );
    for (path, method) in [("/api/v1/threads", "post"), (comments, "delete")] {
        assert!(full["paths"][path][method]["security"]
            .as_array()
            .unwrap()
            .contains(&json!({"NyxIDServiceAccount":[]})));
    }
}

#[tokio::test]
async fn local_nyxid_is_limited_to_loopback_in_cluster_builds() {
    let mut env = settings();
    for (base, local) in [
        ("http://localhost:13001", true),
        ("http://127.0.0.1:13001", true),
        ("http://localhost.example.org", false),
        ("http://localhost@remote.test", false),
        ("http://user@localhost", false),
    ] {
        for (name, suffix) in [
            ("NYXID_BASE_URL", ""),
            (
                "NYXID_OAUTH_DISCOVERY_URL",
                "/.well-known/openid-configuration",
            ),
            ("NYXID_JWT_ISSUER", ""),
            ("NYXID_JWKS_URL", "/.well-known/jwks.json"),
        ] {
            env.insert(name.into(), format!("{base}{suffix}"));
        }
        env.insert("NYXID_JWT_AUDIENCE".into(), ORIGIN.into());
        env.insert("NYXID_SERVICE_ID".into(), "dev".into());
        assert_eq!(
            Application::new(defaults(), &env).await.is_ok(),
            local && cfg!(all(feature = "local-cluster", debug_assertions)),
            "{base}"
        );
    }
}

#[tokio::test]
async fn account_links_follow_the_hosted_deployment_identity() {
    let mut env = Settings::from([
        ("NYXID_SERVICE_ID".into(), "custom".into()),
        (
            "NYXID_JWT_ISSUER".into(),
            "https://nyx-api.chrono-ai.fun".into(),
        ),
        ("NYXID_JWKS_URL".into(), "https://api.nyxid.ai/keys".into()),
        ("NYXID_JWT_AUDIENCE".into(), ORIGIN.into()),
    ]);
    let config = |app: App| async move {
        expect(
            &app,
            M::GET,
            "/api/app",
            &HeaderMap::new(),
            Value::Null,
            200,
        )
        .await
    };
    let a = Application::new(defaults(), &env).await.unwrap();
    assert_eq!(config(a).await["agentService"], json!({"id":"custom"}));
    env.insert("NYXID_JWT_ISSUER".into(), "https://auth.nyxid.ai".into());
    let a = Application::new(defaults(), &env).await.unwrap();
    assert_eq!(config(a).await["agentService"], json!({"id":"custom"}));
    env.insert("NYXID_ADDITIONAL_SERVICE_IDS".into(), "extra,".into());
    assert!(Application::new(defaults(), &env).await.is_err());
    env.remove("NYXID_ADDITIONAL_SERVICE_IDS");
    env.insert("NYXID_CATALOG_SLUG".into(), "studio".into());
    assert!(Application::new(defaults(), &env).await.is_err());
    env.insert("NYXID_CATALOG_SERVICE_ID".into(), "canonical".into());
    let a = Application::new(defaults(), &env).await.unwrap();
    assert_eq!(
        config(a).await["agentService"],
        json!({"id":"canonical","catalogSlug":"studio"})
    );
    env.insert("NYXID_JWT_ISSUER".into(), "https://id.example".into());
    let a = Application::new(defaults(), &env).await.unwrap();
    assert!(config(a).await.get("agentService").is_none());
}

#[tokio::test]
async fn service_setup_requires_the_account_shown_and_an_explicit_browser_post() {
    let mut app = Application::new(defaults(), &settings()).await.unwrap();
    Arc::get_mut(&mut app).unwrap().config.agent_service = Some(catalog::AgentService {
        id: "studio-id".into(),
        catalog_slug: Some("studio".into()),
    });
    let service = router(app.clone()).await.unwrap();
    let post = |headers: HeaderMap| {
        let mut request = Request::post("/api/auth/nyxid/service")
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from("subject=alice&lang=zh"))
            .unwrap();
        request.headers_mut().extend(headers);
        service.clone().oneshot(request)
    };
    let different_user = post(browser(&app, "bob", None)).await.unwrap();
    assert_eq!(different_user.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        different_user.headers()["location"],
        "/zh/account?auth=serviceSignIn"
    );
    let mut wrong_origin = browser(&app, "alice", None);
    wrong_origin.insert("origin", "https://other.example".parse().unwrap());
    assert_eq!(
        post(wrong_origin).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        post(browser(&app, "alice", None)).await.unwrap().headers()["location"],
        "/zh/account?auth=serviceSignIn"
    );
}

#[tokio::test]
async fn observatory_presets_are_served_as_application_defaults() {
    for theme in ["holo", "matrix", "light"] {
        let defaults = json!({"name":"Observatory","permissionNamespace":"fixture","layout":"observatory","theme":theme});
        let app = Application::new(defaults.clone(), &Settings::new())
            .await
            .unwrap();
        let config = expect(
            &app,
            M::GET,
            "/api/app",
            &HeaderMap::new(),
            Value::Null,
            200,
        )
        .await;
        assert_eq!(config["layout"], defaults["layout"]);
        assert_eq!(config["theme"], defaults["theme"]);
    }
}

#[tokio::test]
async fn workspace_modules_are_explicit_and_typed() {
    for (modules, enabled) in [(None, false), (Some(json!({"notifications":true})), true)] {
        let mut config = defaults();
        if let Some(flags) = modules {
            config["modules"] = flags;
        }
        let app = Application::new(config, &Settings::new()).await.unwrap();
        let result = expect(
            &app,
            M::GET,
            "/api/app",
            &HeaderMap::new(),
            Value::Null,
            200,
        )
        .await;
        let schema = expect(
            &app,
            M::GET,
            "/api/nyxid/openapi.json",
            &HeaderMap::new(),
            Value::Null,
            200,
        )
        .await;
        assert_eq!(
            schema["components"]["schemas"]["Modules"]["properties"]["activity"]["type"],
            "boolean"
        );
        assert!(
            schema["components"]["schemas"]["DiscussionThreadSummary"]["properties"]["lastReplyAt"]
                .is_object()
        );
        if enabled {
            assert_eq!(
                result["modules"],
                json!({
                    "notifications":true,"activity":false,"connections":false,"analytics":false,
                    "tasks":false,"approvals":false,"costs":false
                })
            );
        } else {
            assert!(result.get("modules").is_none());
        }
    }
    for bad in [
        json!({"analytics":"true"}),
        json!({"secret":"not-a-project-token"}),
    ] {
        let mut config = defaults();
        config["modules"] = bad;
        assert!(Application::new(config, &Settings::new()).await.is_err());
    }
}

#[tokio::test]
async fn startup_and_public_routes() {
    let a = Application::new(defaults(), &Settings::new())
        .await
        .unwrap();
    let h = HeaderMap::new();
    for (m, path, status) in [
        (M::GET, "/api/healthz", 200),
        (M::GET, "/api/app", 200),
        (M::GET, "/api/v1/me", 503),
        (M::GET, "/api/app/nope", 404),
        (M::POST, "/api/app", 405),
        (M::POST, "/api/v1/threads", 401),
    ] {
        expect(&a, m, path, &h, Value::Null, status).await;
    }
    let cfg = expect(&a, M::GET, "/api/app", &h, Value::Null, 200).await;
    assert_eq!(
        cfg,
        json!({"name":"Studio","permissionNamespace":"fixture","assistant":true,"theme":"nyx","layout":"focus"})
    );
    let doc = expect(&a, M::GET, "/api/openapi.json", &h, Value::Null, 200).await;
    assert_eq!(doc["info"]["title"], cfg["name"]);
    assert_eq!(
        doc["paths"]["/api/v1/me"]["get"]["operationId"],
        "getMyIdentity"
    );
    assert_eq!(
        doc["paths"]["/api/v1/threads"]["post"]["operationId"],
        "createDiscussionThread"
    );
    assert_eq!(
        doc["components"]["securitySchemes"]["NyxIDProxy"]["name"],
        "X-NyxID-Identity-Token"
    );
    for (field, bad) in [
        ("name", "\ntext"),
        ("name", "  "),
        ("layout", "x"),
        ("theme", "x"),
    ] {
        let mut v = defaults();
        v[field] = json!(bad);
        assert!(Application::new(v, &Settings::new()).await.is_err())
    }
    for (key, value) in [
        ("NYXID_SERVICE_ID", "incomplete"),
        ("NYXID_OAUTH_CLIENT_ID", "incomplete"),
        ("NYX_ASSISTANT_ENABLED", "maybe"),
        ("NYXID_BASE_URL", "http://external.test"),
    ] {
        assert!(
            Application::new(defaults(), &[(key.into(), value.into())].into())
                .await
                .is_err()
        )
    }
    let a = Application::new(
        defaults(),
        &[("NYX_ASSISTANT_ENABLED".into(), "false".into())].into(),
    )
    .await
    .unwrap();
    assert_eq!(serde_json::to_value(&a.config).unwrap()["assistant"], false);
    assert_eq!(
        expect(&a, M::GET, "/api/auth/nyxid/session", &h, Value::Null, 200).await,
        json!({"enabled":false,"hostedNyxID":false,"user":null})
    );
    let (_, headers, _) = call(&a, M::GET, "/api/auth/nyxid/login?lang=zh", h, Value::Null).await;
    assert_eq!(headers["location"], "/zh/account?auth=unavailable");
}

#[tokio::test]
async fn alias_login_begins_at_the_callback_origin() {
    let app = Application::new(defaults(), &settings()).await.unwrap();
    let mut headers = HeaderMap::new();
    headers.insert("host", "alias.example".parse().unwrap());
    headers.insert("cookie", "__Host-chrono-session=stale".parse().unwrap());
    expect(&app, M::GET, "/api/app", &headers, Value::Null, 200).await;
    headers.insert("origin", ORIGIN.parse().unwrap());
    let (status, reply, _) = call(
        &app,
        M::POST,
        "/api/auth/nyxid/logout",
        headers.clone(),
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(reply[SET_COOKIE].to_str().unwrap().contains("Max-Age=0"));
    for (query, language) in [
        ("", "en"),
        ("?lang=zh", "zh"),
        ("?lang=unknown&extra=discard", "en"),
    ] {
        let (status, reply, _) = call(
            &app,
            M::GET,
            &format!("/api/auth/nyxid/login{query}"),
            headers.clone(),
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::FOUND);
        assert_eq!(
            reply[LOCATION],
            format!("{ORIGIN}/api/auth/nyxid/authorize?lang={language}")
        );
        assert!(!reply.contains_key(SET_COOKIE));
    }
}

#[tokio::test]
async fn session_purpose_authority_expiry_and_write_origin() {
    let a = Application::new(defaults(), &settings()).await.unwrap();
    let b = a.browser.as_ref().unwrap();
    let sealed = b.seal("flow-example", "value", now() + 20);
    assert!(b.open::<String>("session", &sealed).is_none());
    assert!(b
        .open::<String>("flow-example", &b.seal("flow-example", "value", now()))
        .is_none());
    let mut h = browser(&a, "user", None);
    h.insert("x-chrono-expected-subject", "other".parse().unwrap());
    expect(&a, M::GET, "/api/auth/nyxid/session", &h, Value::Null, 409).await;
    h.insert("x-chrono-expected-subject", "user".parse().unwrap());
    h.insert("origin", "https://different.test".parse().unwrap());
    expect(&a, M::POST, "/api/auth/nyxid/logout", &h, Value::Null, 403).await;
    let (_, headers, _) = call(
        &a,
        M::GET,
        "/api/auth/nyxid/callback?state=bad",
        h,
        Value::Null,
    )
    .await;
    assert_eq!(headers["location"], "/en/account?auth=failed");
}

pub(crate) struct MockServer {
    pub(crate) url: Url,
    task: tokio::task::JoinHandle<()>,
}
impl MockServer {
    pub(crate) async fn start(routes: Router) -> Self {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/", socket.local_addr().unwrap())).unwrap();
        let task = tokio::spawn(async move { axum::serve(socket, routes).await.unwrap() });
        Self { url, task }
    }
}
impl Drop for MockServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[tokio::test]
async fn typed_setup_preserves_inventory_destinations_and_provider_statuses() {
    let mut app = Application::new(defaults(), &settings()).await.unwrap();
    let inventory = Arc::new(Mutex::new((StatusCode::OK, json!({"keys":[]}))));
    let entry = Arc::new(Mutex::new((StatusCode::OK, setup_catalog())));
    let link = Arc::new(Mutex::new((
        StatusCode::OK,
        json!({
            "id":"link", "expires_at":"2026-12-28T12:00:00Z",
            "connect_url":"https://nyxid.ai/connect/nyx_clk_fixture"
        }),
    )));
    let posts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let callers = Arc::new(Mutex::new(Vec::new()));
    let provider = MockServer::start(
        Router::new()
            .route(
                "/api/v1/keys",
                get({
                    let inventory = inventory.clone();
                    let callers = callers.clone();
                    move |headers: HeaderMap| {
                        let (status, value) = inventory.lock().unwrap().clone();
                        callers
                            .lock()
                            .unwrap()
                            .push(headers["authorization"].clone());
                        async move { (status, Json(value)) }
                    }
                }),
            )
            .route(
                "/api/v1/catalog/studio",
                get({
                    let entry = entry.clone();
                    move || {
                        let (status, value) = entry.lock().unwrap().clone();
                        async move { (status, Json(value)) }
                    }
                }),
            )
            .route(
                "/api/v1/connect-links",
                post({
                    let link = link.clone();
                    let posts = posts.clone();
                    move |Json(input): Json<Value>| {
                        assert_eq!(input, json!({"service_slug":"studio"}));
                        posts.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let (status, value) = link.lock().unwrap().clone();
                        async move { (status, Json(value)) }
                    }
                }),
            ),
    )
    .await;
    Arc::get_mut(&mut app).unwrap().org_base = provider.url.join("ignored-prefix/").unwrap();
    let service = catalog::AgentService {
        id: "studio-id".into(),
        catalog_slug: Some("studio".into()),
    };
    let first = grant("https://issuer.example", "caller-one");
    let second = grant("https://issuer.example", "caller-two");
    let destination = || service_setup::destination(&app, &first, &service, "studio", ORIGIN);
    assert_eq!(
        destination().await.unwrap().as_str(),
        "https://nyxid.ai/connect/nyx_clk_fixture"
    );
    let mut personal = setup_connection();
    *inventory.lock().unwrap() = (StatusCode::OK, json!({"keys":[personal]}));
    assert_eq!(
        destination().await.unwrap().as_str(),
        "https://nyxid.ai/keys?tab=nyxid&action=setup-agent&service=mine"
    );
    service_setup::destination(&app, &second, &service, "studio", ORIGIN)
        .await
        .unwrap();
    {
        let observed = callers.lock().unwrap();
        assert!(observed[1] == format!("Bearer {first}"));
        assert!(observed[2] == format!("Bearer {second}"));
    }
    personal["is_active"] = json!(false);
    *inventory.lock().unwrap() = (StatusCode::OK, json!({"keys":[personal]}));
    assert_eq!(
        destination().await.unwrap().as_str(),
        "https://nyxid.ai/keys/services/catalog:studio-id"
    );
    personal["is_active"] = json!(true);
    *inventory.lock().unwrap() = (StatusCode::OK, json!({"keys":[personal,personal]}));
    assert_eq!(
        destination().await.unwrap().as_str(),
        "https://nyxid.ai/keys/services/catalog:studio-id"
    );
    personal["credential_source"] = organization_source();
    *inventory.lock().unwrap() = (StatusCode::OK, json!({"keys":[personal]}));
    assert_eq!(
        destination().await.unwrap().as_str(),
        "https://nyxid.ai/connect/nyx_clk_fixture"
    );
    personal["catalog_service_id"] = json!("another-id");
    *inventory.lock().unwrap() = (StatusCode::OK, json!({"keys":[personal]}));
    assert_eq!(
        destination().await.unwrap_err().0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    let before = posts.load(std::sync::atomic::Ordering::Relaxed);
    for status in [401, 403, 404, 409, 429, 500, 503] {
        *inventory.lock().unwrap() = (
            StatusCode::from_u16(status).unwrap(),
            json!({"error":"refused"}),
        );
        let error = destination().await.unwrap_err();
        assert_eq!(error.0.as_u16(), if status == 401 { 401 } else { 503 });
    }
    for evidence in [
        json!({"keys":[{"id":"incomplete"}]}),
        json!({}),
        json!({"keys":null}),
    ] {
        *inventory.lock().unwrap() = (StatusCode::OK, evidence);
        assert_eq!(
            destination().await.unwrap_err().0,
            StatusCode::SERVICE_UNAVAILABLE
        );
    }
    let mut metadata = setup_connection();
    metadata
        .as_object_mut()
        .unwrap()
        .remove("credential_source");
    metadata["skills_manifest_digest"] = json!("");
    metadata["recommended_skills"] = Value::Null;
    let metadata = json!({"keys":[metadata]});
    assert!(matches!(
        serde_json::from_value::<nyxid_api::KeyListReadResponse>(metadata.clone()).unwrap(),
        nyxid_api::KeyListReadResponse::KeyMetadataListResponse(_)
    ));
    *inventory.lock().unwrap() = (StatusCode::OK, metadata);
    assert_eq!(
        destination().await.unwrap_err().0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(posts.load(std::sync::atomic::Ordering::Relaxed), before);
    *inventory.lock().unwrap() = (StatusCode::OK, json!({"keys":[]}));
    for invalid in [
        "https://other.example",
        "https://portal.example/private",
        "not a URL",
    ] {
        let mut wrong = setup_catalog();
        wrong["base_url"] = json!(invalid);
        *entry.lock().unwrap() = (StatusCode::OK, wrong);
        assert_eq!(
            destination().await.unwrap_err().0,
            StatusCode::SERVICE_UNAVAILABLE
        );
    }
    *entry.lock().unwrap() = (StatusCode::OK, setup_catalog());
    for invalid in [
        "https://other.example/connect/nyx_clk_fixture",
        "http://nyxid.ai/connect/nyx_clk_fixture",
        "https://nyxid.ai/connect/",
    ] {
        link.lock().unwrap().1["connect_url"] = json!(invalid);
        assert_eq!(
            destination().await.unwrap_err().0,
            StatusCode::SERVICE_UNAVAILABLE
        );
    }
}

#[tokio::test]
async fn library_transport_bounds_bodies_preserves_status_and_never_follows_redirects() {
    let provider = MockServer::start(
        Router::new()
            .route("/body", get(|| async { "1234" }))
            .route(
                "/redirect",
                get(|| async { (StatusCode::FOUND, [("location", "/body")], "") }),
            )
            .route(
                "/denied",
                get(|| async { (StatusCode::UNAUTHORIZED, "denied") }),
            )
            .route(
                "/slow",
                get(|| async {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    "late"
                }),
            ),
    )
    .await;
    let transport = identity::Transport(
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_millis(50))
            .build()
            .unwrap(),
    );
    let request = |path: &str| {
        Request::builder()
            .uri(provider.url.join(path).unwrap().as_str())
            .body(Vec::new())
            .unwrap()
    };
    let reply = nyxid_client::Transport::send(&transport, request("body"), 4)
        .await
        .unwrap();
    assert_eq!(reply.body(), b"1234");
    assert!(matches!(
        nyxid_client::Transport::send(&transport, request("body"), 3).await,
        Err(nyxid_client::NoAnswer::Status(StatusCode::OK))
    ));
    assert_eq!(
        nyxid_client::Transport::send(&transport, request("redirect"), 0)
            .await
            .unwrap()
            .status(),
        StatusCode::FOUND
    );
    assert_eq!(
        nyxid_client::Transport::send(&transport, request("denied"), 6)
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert!(matches!(
        nyxid_client::Transport::send(&transport, request("slow"), 4).await,
        Err(nyxid_client::NoAnswer::Lost)
    ));
}

#[tokio::test]
async fn typed_setup_waits_for_the_original_provisioning_response() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let provider = MockServer::start(Router::new().route(
        "/api/v1/keys",
        get(move || {
            let first = count.fetch_add(1, Ordering::SeqCst) == 0;
            async move {
                if first {
                    tokio::time::sleep(Duration::from_millis(4500)).await;
                }
                StatusCode::UNAUTHORIZED
            }
        }),
    ))
    .await;
    let mut app = Application::new(defaults(), &settings()).await.unwrap();
    Arc::get_mut(&mut app).unwrap().org_base = provider.url.clone();
    let service = catalog::AgentService {
        id: "studio-id".into(),
        catalog_slug: Some("studio".into()),
    };
    let result = service_setup::destination(
        &app,
        &grant("https://issuer.example", "caller"),
        &service,
        "studio",
        ORIGIN,
    )
    .await;
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(result.unwrap_err().0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn typed_setup_does_not_retry_a_lost_link_response() {
    let posts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let provider = MockServer::start(
        Router::new()
            .route("/api/v1/keys", get(|| async { Json(json!({"keys":[]})) }))
            .route(
                "/api/v1/catalog/studio",
                get(|| async { Json(setup_catalog()) }),
            )
            .route(
                "/api/v1/connect-links",
                post({
                    let posts = posts.clone();
                    move || {
                        posts.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        async move {
                            axum::response::Response::new(Body::from_stream(
                                futures_util::stream::once(async {
                                    Err::<axum::body::Bytes, _>(std::io::Error::other(
                                        "fixture lost response",
                                    ))
                                }),
                            ))
                        }
                    }
                }),
            ),
    )
    .await;
    let mut app = Application::new(defaults(), &settings()).await.unwrap();
    Arc::get_mut(&mut app).unwrap().org_base = provider.url.clone();
    let service = catalog::AgentService {
        id: "studio-id".into(),
        catalog_slug: Some("studio".into()),
    };
    assert_eq!(
        service_setup::destination(
            &app,
            &grant("https://issuer.example", "caller"),
            &service,
            "studio",
            ORIGIN
        )
        .await
        .unwrap_err()
        .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(posts.load(std::sync::atomic::Ordering::Relaxed), 1);
}

#[tokio::test]
async fn typed_setup_preserves_unauthorized_without_reading_refusal_bodies() {
    use futures_util::StreamExt;
    for mode in ["oversized", "interrupted", "stalled"] {
        let provider = MockServer::start(Router::new().route(
            "/api/v1/keys",
            get(move || async move {
                let body = if mode == "oversized" {
                    Body::from(vec![b'x'; 20 * 1024 * 1024 + 1])
                } else {
                    let first = futures_util::stream::once(async {
                        Ok::<_, std::io::Error>(axum::body::Bytes::from_static(b"{"))
                    });
                    let rest = futures_util::stream::once(async move {
                        tokio::time::sleep(if mode == "stalled" {
                            Duration::from_secs(2)
                        } else {
                            Duration::from_millis(10)
                        })
                        .await;
                        Err::<axum::body::Bytes, _>(std::io::Error::other(
                            "fixture interrupted refusal",
                        ))
                    });
                    Body::from_stream(first.chain(rest))
                };
                axum::response::Response::builder()
                    .status(StatusCode::UNAUTHORIZED)
                    .body(body)
                    .unwrap()
            }),
        ))
        .await;
        let mut app = Application::new(defaults(), &settings()).await.unwrap();
        Arc::get_mut(&mut app).unwrap().org_base = provider.url.clone();
        let service = catalog::AgentService {
            id: "studio-id".into(),
            catalog_slug: Some("studio".into()),
        };
        let result = tokio::time::timeout(
            Duration::from_secs(1),
            service_setup::destination(
                &app,
                &grant("https://issuer.example", "caller"),
                &service,
                "studio",
                ORIGIN,
            ),
        )
        .await;
        assert!(
            result.is_ok(),
            "{mode}: refusal headers must finish the call"
        );
        assert_eq!(
            result.unwrap().unwrap_err().0,
            StatusCode::UNAUTHORIZED,
            "{mode}"
        );
    }
}

#[tokio::test]
async fn library_sign_in_keeps_flow_cookies_locale_and_callback_rejections() {
    let app = Application::new(defaults(), &settings()).await.unwrap();
    let browser = app.browser.as_ref().unwrap();
    browser
        .provider
        .set(Provider {
            issuer: "https://issuer.example".into(),
            authorization_endpoint: Url::parse("https://signin.example/authorize").unwrap(),
            token_endpoint: Url::parse("https://issuer.example/token").unwrap(),
            jwks_uri: Url::parse("https://issuer.example/keys").unwrap(),
            introspection_endpoint: Some("https://issuer.example/introspect".into()),
        })
        .ok()
        .unwrap();
    let (status, headers, _) = call(
        &app,
        M::GET,
        "/api/auth/nyxid/authorize?lang=zh",
        HeaderMap::new(),
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::FOUND);
    let address = Url::parse(headers[LOCATION].to_str().unwrap()).unwrap();
    assert_eq!(
        address.origin().ascii_serialization(),
        "https://signin.example"
    );
    let query: HashMap<_, _> = address.query_pairs().into_owned().collect();
    assert_eq!(query["scope"], "openid profile");
    assert_eq!(
        query["redirect_uri"],
        format!("{ORIGIN}/api/auth/nyxid/callback")
    );
    assert_eq!(query["code_challenge_method"], "S256");
    let cookie = headers[SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let mut flow = HeaderMap::new();
    flow.insert("cookie", cookie.parse().unwrap());
    let purpose = format!("flow-{}", query["state"]);
    let (memory, locale) = browser
        .read::<(SignInMemory, Option<String>)>(&flow, &purpose)
        .unwrap();
    let stored = serde_json::to_value(&memory).unwrap();
    assert_eq!(stored["state"], query["state"]);
    assert_eq!(stored["nonce"], query["nonce"]);
    let verifier = stored["verifier"].as_str().unwrap();
    assert_eq!(locale.as_deref(), Some("zh"));
    assert!(
        B64.encode(digest::digest(&digest::SHA256, verifier.as_bytes())) == query["code_challenge"]
    );
    let callback = format!(
        "/api/auth/nyxid/callback?state={}&error=access_denied",
        query["state"]
    );
    let (_, cancelled, _) = call(&app, M::GET, &callback, flow.clone(), Value::Null).await;
    assert_eq!(cancelled[LOCATION], "/zh/account?auth=cancelled");
    assert!(cancelled[SET_COOKIE]
        .to_str()
        .unwrap()
        .contains("Max-Age=0"));
    let wrong_issuer = format!(
        "/api/auth/nyxid/callback?state={}&code=unused&iss=https%3A%2F%2Fother.example",
        query["state"]
    );
    let (_, failed, _) = call(&app, M::GET, &wrong_issuer, flow.clone(), Value::Null).await;
    assert_eq!(failed[LOCATION], "/zh/account?auth=failed");
    flow.append("cookie", cookie.parse().unwrap());
    let (_, duplicate, _) = call(&app, M::GET, &callback, flow, Value::Null).await;
    assert!(duplicate[LOCATION]
        .to_str()
        .unwrap()
        .ends_with("auth=failed"));
    let expired = browser.seal(&purpose, (memory, Some("zh")), now());
    let mut old = HeaderMap::new();
    old.insert(
        "cookie",
        format!("__Host-chrono-{purpose}={expired}")
            .parse()
            .unwrap(),
    );
    let (_, expired, _) = call(&app, M::GET, &callback, old, Value::Null).await;
    assert!(expired[LOCATION].to_str().unwrap().ends_with("auth=failed"));
}

#[tokio::test]
async fn id_token_library_binds_claims_without_signature_failure_fallback() {
    let keys =
        nyxid_client::Jwks::from_json(&serde_json::to_vec(&jwks().await.0).unwrap()).unwrap();
    let access = grant("https://issuer.example", "alice");
    let expected = nyxid_client::Expected {
        client_id: "client",
        issuers: &["https://issuer.example"],
        nonce: Some("nonce"),
        access_token: Some(&access),
    };
    let claims = json!({"sub":"alice", "iss":"https://issuer.example", "aud":"client", "iat":now(), "exp":now()+600, "nonce":"nonce", "name":"Alice"});
    let verify = |token: &str| nyxid_client::verify_id_token(token, &keys, &expected);
    let person = verify(&signed(&claims)).unwrap();
    assert_eq!(person.subject, "alice");
    assert_eq!(person.name.as_deref(), Some("Alice"));
    assert_eq!(person.issuer, claims["iss"]);
    assert_eq!(person.expires, claims["exp"].as_i64().unwrap());
    for (field, value) in [
        ("nonce", json!("other")),
        ("aud", json!("other")),
        ("iss", json!("https://other.example")),
        ("exp", json!(now() - 1)),
        ("iat", json!(now() + 60)),
        ("nbf", json!(now() + 60)),
        ("sub", json!("")),
        ("at_hash", json!("wrong")),
        ("iat", Value::Null),
    ] {
        let mut invalid = claims.clone();
        invalid[field] = value;
        assert!(verify(&signed(&invalid)).is_err(), "{field}");
    }
    let mut hashed = claims.clone();
    hashed["azp"] = json!("client");
    hashed["at_hash"] =
        json!(B64.encode(&digest::digest(&digest::SHA256, access.as_bytes()).as_ref()[..16]));
    assert!(verify(&signed(&hashed)).is_ok());
    let mut damaged = signed(&claims).into_bytes();
    let signature = damaged.iter().rposition(|byte| *byte == b'.').unwrap() + 1;
    damaged[signature] = if damaged[signature] == b'A' {
        b'B'
    } else {
        b'A'
    };
    assert!(verify(&String::from_utf8(damaged).unwrap()).is_err());
    let mut legacy = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
    let token = jsonwebtoken::encode(&legacy, &claims, &SIGNER).unwrap();
    assert!(verify(&token).is_err());
    legacy.kid = Some("test".into());
    legacy.typ = Some("legacy-id-token".into());
    let token = jsonwebtoken::encode(&legacy, &claims, &SIGNER).unwrap();
    assert!(verify(&token).is_err());
}

#[tokio::test]
async fn pre_migration_session_and_grant_envelopes_remain_readable() {
    let app = Application::new(defaults(), &settings()).await.unwrap();
    let browser = app.browser.as_ref().unwrap();
    let legacy = |purpose: &str, value: Value, nonce: [u8; 12]| {
        let key =
            aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, &[7; 32]).unwrap());
        let associated = serde_json::to_vec(&(ORIGIN, "client", DISCOVERY, purpose)).unwrap();
        let mut bytes = serde_json::to_vec(&json!([now() + 600, value])).unwrap();
        key.seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::from(associated),
            &mut bytes,
        )
        .unwrap();
        B64.encode([nonce.as_slice(), &bytes].concat())
    };
    let session = legacy(
        "session",
        json!({"user":{"subject":"legacy-user","name":"Legacy"},"grant":"legacy-grant"}),
        [1; 12],
    );
    let restored = browser.open::<Session>("session", &session).unwrap();
    assert_eq!(restored.user.subject, "legacy-user");
    assert_eq!(restored.grant.as_deref(), Some("legacy-grant"));
    let purpose = "grant:legacy-user:legacy-grant";
    let access = grant("https://issuer.example", "legacy-user");
    let grant = legacy(purpose, json!(access), [2; 12]);
    assert!(browser.open::<String>(purpose, &grant).unwrap() == access);
    assert!(browser
        .open::<String>("grant:other:legacy-grant", &grant)
        .is_none());
    assert_eq!(
        access_policy::session_end(now() + 7200, now()),
        now() + 3600
    );
}

async fn slow_keys() -> Body {
    let document = serde_json::to_vec(&jwks().await.0).unwrap();
    Body::from_stream(futures_util::stream::once(async move {
        tokio::time::sleep(Duration::from_secs(6)).await;
        Ok::<_, std::io::Error>(document)
    }))
}

#[tokio::test]
async fn proxy_library_deadline_cannot_replace_the_existing_body_read_contract() {
    let provider = MockServer::start(Router::new().route("/keys", get(slow_keys))).await;
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap();
    let uri = provider.url.join("keys").unwrap();
    let client = nyxid_client::NyxId::builder("https://issuer.example")
        .endpoint(nyxid_client::Endpoint::PublicKeys, uri.as_str())
        .transport(identity::Transport(http.clone()))
        .build()
        .unwrap();
    let services = [nyxid_client::Service {
        id: "service".into(),
        audience: "audience".into(),
    }];
    let token = signed(
        &json!({"sub":"alice","iss":"https://issuer.example","aud":"audience","iat":now(),"exp":now()+60,"jti":"assertion","nyx_service_id":"service"}),
    );
    let app = Application::new(defaults(), &settings()).await.unwrap();
    let configured = identity::client(&app, "https://issuer.example", &uri)
        .unwrap()
        .build()
        .unwrap();
    let (original, library) = tokio::join!(
        configured.identity(&services, &token),
        client.identity(&services, &token)
    );
    assert!(original.is_ok());
    assert!(matches!(
        library,
        Err(nyxid_client::Error::Unavailable(
            nyxid_client::NoAnswer::TooSlow
        ))
    ));
}
pub(crate) async fn jwks() -> Json<Value> {
    let mut key =
        jsonwebtoken::jwk::Jwk::from_encoding_key(&SIGNER, jsonwebtoken::Algorithm::RS256).unwrap();
    key.common.key_id = Some("test".into());
    Json(json!({"keys":[key]}))
}

#[tokio::test]
async fn public_nyxid_issuer_aliases_allow_mixed_identity_and_delegation() {
    const CUSTOM: &str = "https://third.example";
    const NEW: &str = "https://auth.nyxid.ai";
    const OLD: &str = "https://nyx-api.chrono-ai.fun";
    let keys = MockServer::start(Router::new().route("/keys", get(jwks))).await;
    let app = Application::new(defaults(), &settings()).await.unwrap();
    let make_client = |issuer: &str| {
        identity::client(&app, issuer, &keys.url.join("keys").unwrap())
            .unwrap()
            .build()
            .unwrap()
    };
    let assertion = |issuer: &str, id: &str| {
        signed(&json!({"iss":issuer,"aud":"audience","sub":"alice",
            "iat":now(),"exp":now()+60,"jti":id,"nyx_service_id":"service"}))
    };
    let delegated = |issuer: &str, audience: &str| {
        signed(&json!({"iss":issuer,"aud":audience,"sub":"alice",
            "iat":now(),"exp":now()+300,"jti":"delegation","token_type":"access",
            "scope":"account:read","act":{"sub":"studio"},"delegated":true,
            "delegation_origin":"service"}))
    };
    let services = [nyxid_client::Service {
        id: "service".into(),
        audience: "audience".into(),
    }];
    for (configured, asserted, token_issuer) in [
        (NEW, NEW, OLD),
        (NEW, OLD, NEW),
        (OLD, OLD, NEW),
        (OLD, NEW, OLD),
        (CUSTOM, CUSTOM, CUSTOM),
    ] {
        let client = make_client(configured);
        let identity = client
            .identity(&services, &assertion(asserted, "identity"))
            .await
            .unwrap()
            .repeatable();
        let token = delegated(token_issuer, token_issuer);
        assert_eq!(
            client.delegation(&token).await.unwrap().subject,
            identity.subject
        );
        let bearer = access(token_issuer, "alice", "forwarded", Some("other-app"));
        client.forwarded_token(&identity, &bearer).await.unwrap();
        assert!(policy::same_issuer(configured, token_issuer));
        assert!(!policy::grant_provider(
            false,
            policy::same_issuer(configured, token_issuer)
        ));
    }
    for (configured, foreign) in [(NEW, CUSTOM), (CUSTOM, OLD)] {
        let client = make_client(configured);
        assert!(client
            .identity(&services, &assertion(foreign, "foreign"))
            .await
            .is_err());
        assert!(client
            .delegation(&delegated(foreign, configured))
            .await
            .is_err());
        assert!(client
            .delegation(&delegated(configured, foreign))
            .await
            .is_err());
        assert!(!policy::same_issuer(configured, foreign));
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI and TEST_REDIS_URL"]
async fn redis_proxy_validates_signature_claims_and_single_use() {
    proxy_contract(Some(std::env::var("TEST_REDIS_URL").unwrap())).await;
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn default_proxy_validates_signature_claims_and_single_use() {
    proxy_contract(None).await;
}

async fn proxy_contract(redis_url: Option<String>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    const ISSUER: &str = "https://id.example";
    let calls = Arc::new(AtomicUsize::new(0));
    let identity_calls = Arc::new(AtomicUsize::new(0));
    let userinfo_calls = Arc::new(AtomicUsize::new(0));
    let identity_data = Arc::new(Mutex::new(json!({
        "active":true,"sub":"alice","iss":"https://id.example","exp":now()+600,
        "token_type":"access","roles":["editor","admin","editor"],"groups":[],
        "permissions":["draft:read","  invalid"],"scope":"openid profile"
    })));
    let keys = MockServer::start(
        Router::new()
            .route("/keys", get(jwks))
            .route(
                "/oauth/introspect",
                post({
                    let count = identity_calls.clone();
                    let data = identity_data.clone();
                    move |axum::Form(form): axum::Form<HashMap<String, String>>| {
                        let data = data.clone();
                        count.fetch_add(1, Ordering::SeqCst);
                        async move {
                            assert_eq!(
                                form.get("token").map(String::as_str),
                                Some(grant(ISSUER, "alice").as_str())
                            );
                            assert_eq!(form["client_id"], "client");
                            assert_eq!(form["client_secret"], "test-client-secret");
                            Json(data.lock().unwrap().clone())
                        }
                    }
                }),
            )
            .route(
                "/oauth/userinfo",
                get(|h: HeaderMap| async move {
                    let sub = if h["authorization"] == forwarded(ISSUER,"bob","bob-member")
                        || h["authorization"] == forwarded(ISSUER,"alice","wrong-profile") {
                        "bob"
                    } else {
                        "alice"
                    };
                    Json(json!({"sub":sub}))
                }),
            )
            .route(
                "/api/v1/users/me/authorization",
                get(|h: HeaderMap| async move {
                    let active = h["authorization"] != format!("Bearer {}", delegation("disabled"));
                    Json(json!({"id":"alice","is_active":active,"mfa_enabled":true,"display_name_length":null,"avatar_url_length":null,"updated_at":"now"}))
                }),
            )
            .route(
                "/api/v1/users/me",
                get(|h: HeaderMap, Query(query): Query<HashMap<String, String>>| async move {
                    assert_eq!(query.get("view").map(String::as_str), Some("identity"));
                    assert!(!h.contains_key("authorization"));
                    let (id, status) = match h["x-api-key"].to_str().unwrap() {
                        "nyxid_ag_alice" => ("alice", "active"),
                        "nyxid_ag_bob" => ("bob", "active"),
                        "nyxid_ag_disabled" => ("alice", "inactive"),
                        _ => panic!("unexpected key"),
                    };
                    Json(json!({"id":id,"credential_type":"agent_key","agent_key_id":"parent",
                        "scopes":["proxy"],"allow_all_services":true,"allowed_service_ids":[],"status":status}))
                }),
            )
            .route(
                "/api/v1/orgs",
                get(|h: HeaderMap| async move {
                    assert!(!h.contains_key("authorization"));
                    assert!(h["x-api-key"] == "nyxid_ag_alice");
                    Json(json!({"orgs":[{"id":"org","slug":"org","your_role":"member",
                        "created_at":"then","display_name":"Organization","avatar_url":null,
                        "contact_email":null}]}))
                }),
            )
            .route(
                "/api/v1/orgs/org/authorization",
                get(|h: HeaderMap| async move {
                    if h.contains_key("x-api-key") {
                        assert!(h["x-api-key"] == "nyxid_ag_alice");
                        assert!(!h.contains_key("authorization"));
                        return org_authorization("org", "member");
                    }
                    let auth = &h["authorization"];
                    let role = if *auth == format!("Bearer {}", grant(ISSUER,"alice")) || *auth == format!("Bearer {}",delegation("delegated-admin")) {
                        "admin"
                    } else if *auth == format!("Bearer {}", delegation("member-token")) || *auth == forwarded(ISSUER,"alice","member-token") || *auth == forwarded(ISSUER,"bob","bob-member") {
                        "member"
                    } else if *auth == forwarded(ISSUER,"alice","viewer-token") {
                        "viewer"
                    } else {
                        panic!("unexpected role credential");
                    };
                    org_authorization("org",role)
                }),
            )
            .layer(axum::middleware::from_fn({
                let calls = calls.clone();
                let userinfo = userinfo_calls.clone();
                move |req: Request<Body>, next: axum::middleware::Next| {
                    if req.uri().path() == "/oauth/userinfo" {
                        userinfo.fetch_add(1, Ordering::SeqCst);
                    }
                    calls.fetch_add(1, Ordering::SeqCst);
                    async move { next.run(req).await }
                }
            })),
    )
    .await;
    let mut e: Settings = [
        ("NYXID_ADDITIONAL_SERVICE_IDS", "admin-service"),
        ("NYXID_CATALOG_SERVICE_ID", "catalog-id"),
        ("NYXID_CATALOG_SLUG", "studio"),
        ("NYXID_SERVICE_ID", "service"),
        ("NYXID_JWT_ISSUER", "https://id.example"),
        ("NYXID_JWKS_URL", "https://id.example/keys"),
        ("NYXID_JWT_AUDIENCE", "portal"),
    ]
    .map(|(k, v)| (k.into(), v.into()))
    .into();
    e.insert(
        "MONGODB_URI".into(),
        std::env::var("TEST_MONGODB_URI").unwrap(),
    );
    e.insert(
        "MONGODB_DATABASE".into(),
        format!("rust_proxy_test_{}", ObjectId::new()),
    );
    e.extend(settings());
    e.insert("NYXID_ORG_ID".into(), "org".into());
    if let Some(url) = redis_url {
        e.insert("EVENT_STORE_PROVIDER".into(), "redis".into());
        e.insert("REDIS_URL".into(), url);
    }
    let replica = || async {
        let mut app = Application::new(defaults(), &e).await.unwrap();
        let state = Arc::get_mut(&mut app).unwrap();
        state.org_base = keys.url.clone();
        assert!(state
            .browser
            .as_ref()
            .unwrap()
            .provider
            .set(Provider {
                issuer: "https://id.example".into(),
                authorization_endpoint: keys.url.join("authorize").unwrap(),
                token_endpoint: keys.url.join("token").unwrap(),
                jwks_uri: keys.url.join("keys").unwrap(),
                introspection_endpoint: Some(
                    keys.url.join("oauth/introspect").unwrap().to_string()
                ),
            })
            .is_ok());
        state.identity.test_key_url(keys.url.join("keys").unwrap());
        app
    };
    let a = replica().await;
    let b = replica().await;
    let mut claims = json!({"iss":"https://id.example","aud":"portal","sub":"alice","nyx_service_id":"service","iat":now(),"exp":now()+60,"jti":"single"});
    let make = |c: &Value| {
        let mut h = HeaderMap::new();
        h.insert("x-nyxid-identity-token", signed(c).parse().unwrap());
        h
    };
    let mut catalog = claims.clone();
    catalog["nyx_service_id"] = json!("catalog-id");
    catalog["jti"] = json!("catalog-first");
    let response = call(&a, M::GET, "/api/v1/me", make(&catalog), Value::Null).await;
    assert_eq!(
        response.2,
        json!({"subject":"alice","serviceId":"catalog-id"})
    );
    expect(&a, M::GET, "/api/v1/me", &make(&catalog), Value::Null, 401).await;
    let mut admin = catalog.clone();
    admin["nyx_service_id"] = json!("admin-service");
    let response = expect(&a, M::GET, "/api/v1/me", &make(&admin), Value::Null, 200).await;
    assert_eq!(response["serviceId"], "admin-service");
    expect(&a, M::GET, "/api/v1/me", &make(&admin), Value::Null, 401).await;
    let h = make(&claims);
    let (first, second) = tokio::join!(
        call(&b, M::GET, "/api/v1/me", h.clone(), Value::Null),
        call(&a, M::GET, "/api/v1/me", h.clone(), Value::Null)
    );
    let (accepted, replayed) = if first.0 == StatusCode::OK {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(accepted.0, StatusCode::OK);
    assert_eq!(accepted.2, json!({"subject":"alice","serviceId":"service"}));
    assert_eq!(replayed.0, StatusCode::UNAUTHORIZED);
    assert_eq!(replayed.2, json!({"error":"invalid_identity"}));
    drop(a);
    drop(b);
    let a = replica().await;
    expect(&a, M::GET, "/api/v1/me", &h, Value::Null, 401).await;
    claims["jti"] = json!("fresh");
    for (k, v) in [
        ("exp", json!(now() - 1)),
        ("exp", json!(now() + 300)),
        ("aud", json!("elsewhere")),
        ("iss", json!("wrong")),
        ("token_type", json!("access")),
        ("nyx_service_id", json!("other")),
    ] {
        let mut c = claims.clone();
        c[k] = v;
        expect(&a, M::GET, "/api/v1/me", &make(&c), Value::Null, 401).await;
    }
    let mut malformed = make(&claims);
    let mut s = malformed["x-nyxid-identity-token"]
        .to_str()
        .unwrap()
        .to_owned();
    let i = s.rfind('.').unwrap() + 1;
    s.replace_range(i..i + 1, if &s[i..i + 1] == "A" { "B" } else { "A" });
    malformed.insert("x-nyxid-identity-token", s.parse().unwrap());
    expect(&a, M::GET, "/api/v1/me", &malformed, Value::Null, 401).await;
    let fresh_claims = |subject: &str| {
        let mut c = claims.clone();
        let issued = now();
        c["jti"] = json!(ObjectId::new().to_hex());
        c["sub"] = json!(subject);
        c["iat"] = json!(issued);
        c["exp"] = json!(issued + 60);
        c
    };
    let fresh = |subject: &str| make(&fresh_claims(subject));
    let create = json!({"title":"Agent topic","body":"first","ownerType":"personal"});
    // With forward_access_token, NyxID forwards the original bearer with a new assertion on every call.
    let forwarded_request = |token: &str| {
        let mut c = fresh_claims("alice");
        c["principal_kind"] = json!("agent");
        if nyxid_client::is_agent_key(token) {
            c["owner_sub"] = json!("alice");
            c["api_key_id"] = json!("parent");
        }
        let mut h = make(&c);
        h.insert("authorization", format!("Bearer {token}").parse().unwrap());
        h
    };
    let refused = delegation("delegated-admin");
    let before = calls.load(Ordering::SeqCst);
    for token in ["nyxid_ag_alice", &refused] {
        let private = expect(
            &a,
            M::POST,
            "/api/v1/threads",
            &forwarded_request(token),
            create.clone(),
            201,
        )
        .await;
        assert_eq!(private["thread"]["ownerId"], "alice");
        assert_eq!(private["thread"]["visibility"], "private");
        expect(
            &a,
            M::GET,
            "/api/v1/threads",
            &forwarded_request(token),
            Value::Null,
            200,
        )
        .await;
    }
    assert_eq!(calls.load(Ordering::SeqCst), before);
    let context = expect(
        &a,
        M::GET,
        "/api/v1/discussions/context",
        &forwarded_request("nyxid_ag_alice"),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(
        context["organizations"],
        json!([{"id":"org","name":"Organization","role":"member"}])
    );
    assert!(!context.to_string().contains("nyxid_ag_"));
    assert_eq!(calls.load(Ordering::SeqCst), before + 2);
    let org_threads = "/api/v1/threads?space=organization&orgId=org";
    expect(
        &a,
        M::GET,
        org_threads,
        &forwarded_request("nyxid_ag_alice"),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(calls.load(Ordering::SeqCst), before + 4);
    for (token, error, reads) in [
        ("nyxid_ag_bob", "invalid_identity", 1),
        ("nyxid_ag_disabled", "invalid_identity", 1),
        (refused.as_str(), "organization_sign_in_required", 0),
    ] {
        let before = calls.load(Ordering::SeqCst);
        let denied = expect(
            &a,
            M::GET,
            org_threads,
            &forwarded_request(token),
            Value::Null,
            401,
        )
        .await;
        assert_eq!(denied["error"], error);
        assert_eq!(calls.load(Ordering::SeqCst) - before, reads);
    }
    let first_call = fresh("alice");
    let row = expect(
        &a,
        M::POST,
        "/api/v1/threads",
        &first_call,
        create.clone(),
        201,
    )
    .await;
    expect(&a, M::POST, "/api/v1/threads", &first_call, create, 401).await;
    let thread = &row["thread"];
    assert_eq!(thread["ownerId"], "alice");
    assert_eq!(
        thread["permissions"],
        json!({"edit":true,"changeVisibility":true,"comment":true,"delete":false})
    );
    let path = format!("/api/v1/threads/{}", thread["id"].as_str().unwrap());
    let reply_path = format!("{path}/comments");
    let edit = json!({"body":"edited","expectedVisibility":"private"});
    expect(&a, M::PATCH, &path, &fresh("bob"), edit.clone(), 404).await;
    expect(&a, M::PATCH, &path, &fresh("alice"), edit.clone(), 200).await;
    let reply = expect(&a, M::POST, &reply_path, &fresh("alice"), edit.clone(), 201).await;
    let comment = &reply["comment"];
    assert_eq!(comment["permissions"], json!({"edit":true,"delete":false}));
    let comment_path = format!("{reply_path}/{}", comment["id"].as_str().unwrap());
    expect(
        &a,
        M::PATCH,
        &comment_path,
        &fresh("alice"),
        json!({"body":"revised","expectedVisibility":"private"}),
        200,
    )
    .await;
    expect(
        &a,
        M::POST,
        &reply_path,
        &fresh("alice"),
        json!({"body":"stale","expectedVisibility":"public"}),
        409,
    )
    .await;
    for target in [&path, &comment_path] {
        expect(&a, M::DELETE, target, &fresh("alice"), Value::Null, 403).await;
    }
    let readback = expect(&a, M::GET, &reply_path, &fresh("alice"), Value::Null, 200).await;
    assert_eq!(readback["comments"][0]["body"], "revised");
    let org_create =
        json!({"ownerType":"organization","orgId":"alice","title":"internal","body":"test"});
    expect(
        &a,
        M::POST,
        "/api/v1/threads",
        &fresh("alice"),
        org_create,
        403,
    )
    .await;
    let publish = json!({"ownerType":"organization","orgId":"org","visibility":"public","title":"Published","body":"text"});
    for (subject, token, status) in [
        ("alice", "delegated-admin", 201),
        ("alice", "member-token", 403),
        ("bob", "delegated-admin", 401),
        ("alice", "disabled", 401),
    ] {
        let mut h = fresh(subject);
        h.insert(
            "x-nyxid-delegation-token",
            delegation(token).parse().unwrap(),
        );
        expect(&a, M::POST, "/api/v1/threads", &h, publish.clone(), status).await;
    }
    let with_bearer = |subject, token| {
        let mut h = fresh(subject);
        h.insert(
            "authorization",
            forwarded(
                ISSUER,
                if token == "bob-member" {
                    "bob"
                } else {
                    "alice"
                },
                token,
            )
            .parse()
            .unwrap(),
        );
        h
    };
    let internal =
        json!({"ownerType":"organization","orgId":"org","title":"internal","body":"text"});
    let mut both = with_bearer("alice", "viewer-token");
    both.insert(
        "x-nyxid-delegation-token",
        delegation("delegated-admin").parse().unwrap(),
    );
    expect(&a, M::POST, "/api/v1/threads", &both, publish, 201).await;
    expect(
        &a,
        M::POST,
        "/api/v1/threads",
        &with_bearer("alice", "member-token"),
        internal.clone(),
        201,
    )
    .await;
    expect(
        &a,
        M::POST,
        "/api/v1/threads",
        &with_bearer("alice", "viewer-token"),
        internal.clone(),
        403,
    )
    .await;
    for (subject, token, reads) in [("bob", "member-token", 0), ("alice", "wrong-profile", 1)] {
        let before = calls.load(Ordering::SeqCst);
        let error = expect(
            &a,
            M::POST,
            "/api/v1/threads",
            &with_bearer(subject, token),
            internal.clone(),
            401,
        )
        .await;
        assert_eq!(error["error"], "invalid_identity");
        assert_eq!(calls.load(Ordering::SeqCst) - before, reads);
    }
    // Drive the policy through its browser editor and send signed requests to the actual create route.
    let exp = now() + 600;
    let session = async |id: &str, token: String| {
        let cipher = a
            .browser
            .as_ref()
            .unwrap()
            .seal(&format!("grant:alice:{id}"), token, exp);
        a.store
            .grants()
            .await
            .unwrap()
            .insert_one(doc! {
                "_id":id, "subject":"alice", "ciphertext":cipher,
                "expiresAt": DateTime::from_millis((exp * 1000) as i64)
            })
            .await
            .unwrap();
        browser(&a, "alice", Some(id.into()))
    };
    let administrator = session("operator", grant(ISSUER, "alice")).await;
    let body =
        json!({"ownerType":"organization","orgId":"org","title":"Claim-gated post","body":"post"});
    let signed_fields = |fields: Value, token: &str| {
        let mut c = fresh_claims(if token == "bob-member" {
            "bob"
        } else {
            "alice"
        });
        c.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let mut h = make(&c);
        h.insert(
            "authorization",
            forwarded(
                ISSUER,
                if token == "bob-member" {
                    "bob"
                } else {
                    "alice"
                },
                token,
            )
            .parse()
            .unwrap(),
        );
        h
    };
    let make_proxy =
        |field: &str, items: Value, token: &str| signed_fields(json!({(field):items}), token);
    let options = "/api/v1/admin/permissions/claim-options";
    expect(&a, M::GET, options, &HeaderMap::new(), Value::Null, 401).await;
    expect(&a, M::GET, options, &fresh("alice"), Value::Null, 403).await;
    assert_eq!(identity_calls.load(Ordering::SeqCst), 0);
    for (id, token, expected) in [
        ("other-subject", grant(ISSUER, "bob"), "invalid_identity"),
        (
            "other-client",
            access(ISSUER, "alice", "other", Some("another-app")),
            "organization_sign_in_required",
        ),
    ] {
        let before = userinfo_calls.load(Ordering::SeqCst);
        let session = session(id, token).await;
        let error = expect(&a, M::GET, options, &session, Value::Null, 401).await;
        assert_eq!(userinfo_calls.load(Ordering::SeqCst), before);
        assert_eq!(error["error"], expected);
        assert_eq!(identity_calls.load(Ordering::SeqCst), 0);
    }
    let (_, headers, selected) =
        call(&a, M::GET, options, administrator.clone(), Value::Null).await;
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(
        selected,
        json!({"subject":"alice","organizationId":"org","roles":["admin","editor"],
        "groups":[],"permissions":["draft:read"]})
    );
    let original = identity_data.lock().unwrap().clone();
    for (field, value) in [
        ("active", json!(false)),
        ("sub", json!("bob")),
        ("iss", json!("wrong")),
        ("exp", json!(1)),
        ("token_type", json!("refresh")),
        ("roles", json!([false])),
    ] {
        identity_data.lock().unwrap()[field] = value;
        expect(&a, M::GET, options, &administrator, Value::Null, 503).await;
        *identity_data.lock().unwrap() = original.clone();
    }
    let option_requests = identity_calls.load(Ordering::SeqCst);
    let path = "/api/v1/admin/permissions";
    let mut edit = json!({"organizationId":"org","subject":"alice","revision":0,
        "action":"discussion.create-thread","roles":null});
    let send = |h| {
        let body = body.clone();
        let app = &a;
        async move {
            call(app, M::POST, "/api/v1/threads", h, body)
                .await
                .0
                .as_u16()
        }
    };
    let start = calls.load(Ordering::SeqCst);
    assert_eq!(send(with_bearer("alice", "member-token")).await, 201);
    assert_eq!(identity_calls.load(Ordering::SeqCst), option_requests);
    let baseline = calls.load(Ordering::SeqCst) - start;
    assert_eq!(
        baseline, 2,
        "one userinfo and one organization membership request"
    );

    for field in ["roles", "groups", "permissions"] {
        edit["proxyCondition"] = json!({"claim":field,"value":"reviewers"});
        let updated = expect(&a, M::PUT, path, &administrator, edit.clone(), 200).await;
        edit["revision"] = updated["revision"].clone();
        let view = expect(&a, M::GET, path, &administrator, Value::Null, 200).await;
        assert_eq!(view["actions"][1]["proxyCondition"], edit["proxyCondition"]);
        for (items, status) in [
            (json!(["reviewers"]), 201),
            (json!(["Reviewers"]), 403),
            (json!("reviewers"), 401),
            (json!(["reviewers", 1]), 401),
            (Value::Null, 401),
        ] {
            let before = calls.load(Ordering::SeqCst);
            assert_eq!(send(make_proxy(field, items, "member-token")).await, status);
            assert_eq!(
                calls.load(Ordering::SeqCst) - before,
                if status == 401 { 0 } else { baseline }
            );
        }
        assert_eq!(
            send(make_proxy(field, json!(["reviewers"]), "viewer-token")).await,
            403
        );
        assert_eq!(send(with_bearer("alice", "member-token")).await, 403);
        // Independent subjects share the same membership role. Their signed attributes decide the result.
        assert_eq!(
            send(make_proxy(field, json!(["guests"]), "bob-member")).await,
            403
        );
        assert_eq!(
            send(make_proxy(field, json!(["reviewers"]), "bob-member")).await,
            201
        );
        // Fresh assertions with identical evidence agree.
        assert_eq!(
            send(make_proxy(field, json!(["reviewers"]), "member-token")).await,
            201
        );
        assert_eq!(send(administrator.clone()).await, 201);
    }
    let combined = json!({"groups":["reviewers","publishers"],"permissions":["draft:read"]});
    edit["proxyCondition"] = combined.clone();
    let updated = expect(&a, M::PUT, path, &administrator, edit.clone(), 200).await;
    // A stale editor cannot remove the new condition by restoring the previous revision.
    let mut stale = edit.clone();
    stale["proxyCondition"] = Value::Null;
    expect(&a, M::PUT, path, &administrator, stale, 409).await;
    edit["revision"] = updated["revision"].clone();
    let reopened = expect(&a, M::GET, path, &administrator, Value::Null, 200).await;
    assert_eq!(reopened["actions"][1]["proxyCondition"], combined);
    let threads = a.store.threads().await.unwrap();
    let count_posts = || threads.count_documents(doc! {"title":"Claim-gated post"});
    let initial = count_posts().await.unwrap();
    for (fields, status) in [
        (
            json!({"groups":["reviewers"],"permissions":["draft:read"]}),
            201,
        ),
        (
            json!({"groups":["publishers"],"permissions":["draft:read"]}),
            201,
        ),
        (
            json!({"groups":["guests"],"permissions":["draft:read"]}),
            403,
        ),
        (
            json!({"groups":["reviewers"],"permissions":["draft:edit"]}),
            403,
        ),
        (json!({"groups":["reviewers"]}), 403),
        (
            json!({"groups":["reviewers"],"permissions":["draft:read",0]}),
            401,
        ),
    ] {
        let before = calls.load(Ordering::SeqCst);
        assert_eq!(send(signed_fields(fields, "member-token")).await, status);
        assert_eq!(
            calls.load(Ordering::SeqCst) - before,
            if status == 401 { 0 } else { baseline }
        );
    }
    let sufficient_claims = json!({"groups":["publishers"],"permissions":["draft:read"]});
    assert_eq!(
        send(signed_fields(sufficient_claims, "viewer-token")).await,
        403
    );
    assert_eq!(count_posts().await.unwrap(), initial + 2);
    assert_eq!(identity_calls.load(Ordering::SeqCst), option_requests);
    assert_eq!(send(administrator.clone()).await, 201);

    let paths = json!({"anyOf":[
        {"groups":["editors"],"permissions":["draft.write"]},
        {"groups":["on-call"],"permissions":["release.approve"]}
    ]});
    edit["proxyCondition"] = paths.clone();
    let updated = expect(&a, M::PUT, path, &administrator, edit.clone(), 200).await;
    edit["revision"] = updated["revision"].clone();
    let reopened = expect(&a, M::GET, path, &administrator, Value::Null, 200).await;
    assert_eq!(reopened["actions"][1]["proxyCondition"], paths);
    let initial = count_posts().await.unwrap();
    for (group, permission, token, status) in [
        ("editors", "draft.write", "member-token", 201),
        ("on-call", "release.approve", "bob-member", 201),
        ("editors", "release.approve", "member-token", 403),
        ("on-call", "draft.write", "bob-member", 403),
        ("editors", "draft.write", "viewer-token", 403),
    ] {
        let before = calls.load(Ordering::SeqCst);
        let fields = json!({"groups":[group],"permissions":[permission]});
        assert_eq!(send(signed_fields(fields, token)).await, status);
        assert_eq!(calls.load(Ordering::SeqCst) - before, baseline);
    }
    assert_eq!(count_posts().await.unwrap(), initial + 2);
    assert_eq!(identity_calls.load(Ordering::SeqCst), option_requests);
    assert_eq!(send(administrator.clone()).await, 201);

    let mut role_only = edit.clone();
    role_only.as_object_mut().unwrap().remove("proxyCondition");
    let kept = expect(&a, M::PUT, path, &administrator, role_only, 200).await;
    assert_eq!(kept["actions"][1]["proxyCondition"], edit["proxyCondition"]);
    edit["revision"] = kept["revision"].clone();
    for (claim, value, status) in [
        ("groups", "", 400),
        ("permissions", " reviewers", 400),
        ("sub", "alice", 422),
    ] {
        let mut bad = edit.clone();
        bad["proxyCondition"] = json!({"claim":claim,"value":value});
        expect(&a, M::PUT, path, &administrator, bad, status).await;
    }
    for (condition, status) in [
        (json!({}), 400),
        (json!({"anyOf":[]}), 400),
        (json!({"anyOf":[{"groups":["editors"]},{}]}), 400),
        (
            json!({"anyOf":[{"groups":["editors"]},{"permissions":[" "]}]}),
            400,
        ),
        (json!({"anyOf":[{"groups":[]}]}), 422),
        (json!({"anyOf":[{"anyOf":[{"groups":["editors"]}]}]}), 422),
        (
            json!({"anyOf":[{"groups":["editors"]}],"permissions":["draft.write"]}),
            422,
        ),
        (json!({"groups":[]}), 422),
        (json!({"groups":["reviewers"],"roles":null}), 422),
        (json!({"groups":["reviewers"],"permissions":[" "]}), 400),
        (json!({"groups":["reviewers"],"subjects":["alice"]}), 422),
        (
            json!({"claim":"groups","value":"reviewers","roles":["admin"]}),
            422,
        ),
    ] {
        let mut bad = edit.clone();
        bad["proxyCondition"] = condition;
        expect(&a, M::PUT, path, &administrator, bad, status).await;
    }
    edit["proxyCondition"] = Value::Null;
    expect(&a, M::PUT, path, &administrator, edit, 200).await;
    assert_eq!(send(with_bearer("alice", "member-token")).await, 201);
    a.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn oidc_login_pkce_org_roles_and_logout() {
    let mut a = mongo_app().await;
    let params = Arc::new(Mutex::new(HashMap::<String, String>::new()));
    let role = Arc::new(Mutex::new("admin".to_owned()));
    let overrides = Arc::new(Mutex::new(json!({})));
    use std::sync::atomic::{AtomicUsize, Ordering};
    let reads = Arc::new(AtomicUsize::new(0));
    let posts = Arc::new(AtomicUsize::new(0));
    let routes = Router::new()
        .route("/keys", get({
            let reads = reads.clone();
            move || {
                let attempt = reads.fetch_add(1, Ordering::SeqCst);
                async move {
                    match attempt {
                        0 => {
                            use futures_util::StreamExt;
                            let partial = futures_util::stream::once(async { Ok::<_, std::io::Error>("{") });
                            let cut = futures_util::stream::once(async {
                                tokio::time::sleep(Duration::from_millis(20)).await;
                                Err::<&str, _>(std::io::Error::other("interrupted key body"))
                            });
                            Body::from_stream(partial.chain(cut)).into_response()
                        }
                        1 => jwks().await.into_response(),
                        _ => slow_keys().await.into_response(),
                    }
                }
            }
        }))
        .route("/token", post({
            let params = params.clone();
            let overrides = overrides.clone();
            let posts = posts.clone();
            move |Form(form):Form<HashMap<String,String>>| {
                posts.fetch_add(1, Ordering::SeqCst);
                let params = params.clone();
                let overrides = overrides.clone();
                async move {
                    let p = params.lock().unwrap();
                    assert_eq!(form["client_secret"], "test-client-secret");
                    assert_eq!(form["code"], "fixture");
                    assert_eq!(B64.encode(digest::digest(&digest::SHA256,form["code_verifier"].as_bytes())),p["code_challenge"]);
                    let mut claims=json!({"iss":"https://identity.example","aud":"client","sub":"alice","exp":now()+600,"iat":now(),"nonce":p["nonce"]});
                    for (field,value) in overrides.lock().unwrap().as_object().unwrap() {
                        claims[field]=value.clone();
                    }
                    Json(json!({"token_type":"Bearer","access_token":grant("https://identity.example","alice"),"id_token":signed(&claims),"expires_in":300}))
                }
            }
        }))
        .route("/oauth/userinfo",get(|h:HeaderMap|async move {
            assert_eq!(h["authorization"], format!("Bearer {}",grant("https://identity.example","alice")));
            Json(json!({"sub":"alice"}))
        }))
        .route("/api/v1/orgs",get(||async {
            Json(json!({"orgs":[{"id":"org","slug":"Team","your_role":"admin","created_at":"then","display_name":null,"avatar_url":null,"contact_email":null}]}))
        }))
        .route("/api/v1/orgs/org/authorization",get({
            let role=role.clone();
            move || {
                let r=role.lock().unwrap().clone();
                async move {
                    if r=="revoked" {
                        return StatusCode::FORBIDDEN.into_response()
                    }
                    org_authorization("org",&r).into_response()
                }
            }
        }));
    let srv = MockServer::start(routes).await;
    Arc::get_mut(&mut a).unwrap().org_base = srv.url.clone();
    let b = a.browser.as_ref().unwrap();
    assert!(b
        .provider
        .set(Provider {
            issuer: "https://identity.example".into(),
            authorization_endpoint: Url::parse("https://identity.example/authorize").unwrap(),
            token_endpoint: srv.url.join("token").unwrap(),
            jwks_uri: srv.url.join("keys").unwrap(),
            introspection_endpoint: None
        })
        .is_ok());
    let mut ingress = HeaderMap::new();
    ingress.insert("host", "api.internal".parse().unwrap());
    let (_, start, _) = call(
        &a,
        M::GET,
        "/api/auth/nyxid/login?lang=zh&other=ignored",
        ingress.clone(),
        Value::Null,
    )
    .await;
    assert!(!start.contains_key(SET_COOKIE));
    let authorize = Url::parse(start[LOCATION].to_str().unwrap()).unwrap();
    assert_eq!(authorize.origin().ascii_serialization(), ORIGIN);
    assert_eq!(authorize.query(), Some("lang=zh"));
    let (_, reply, _) = call(
        &a,
        M::GET,
        &authorize[url::Position::BeforePath..],
        ingress,
        Value::Null,
    )
    .await;
    let url = Url::parse(reply["location"].to_str().unwrap()).unwrap();
    let q: HashMap<_, _> = url.query_pairs().into_owned().collect();
    assert_eq!(q["code_challenge_method"], "S256");
    *params.lock().unwrap() = q.clone();
    let mut h = HeaderMap::new();
    let flow = reply["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    h.insert("cookie", flow.parse().unwrap());
    let path = format!("/api/auth/nyxid/callback?code=fixture&state={}", q["state"]);
    let (_, cut, _) = call(&a, M::GET, &path, h.clone(), Value::Null).await;
    assert_eq!(cut[LOCATION], "/zh/account?auth=failed");
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    assert_eq!(posts.load(Ordering::SeqCst), 0);
    tokio::time::sleep(Duration::from_millis(1050)).await;
    for invalid in [
        json!({"azp":"another-client"}),
        json!({"aud":["client","another-client"]}),
        json!({"aud":["client","another-client"],"azp":"another-client"}),
    ] {
        *overrides.lock().unwrap() = invalid;
        let (_, refused, _) = call(&a, M::GET, &path, h.clone(), Value::Null).await;
        assert_eq!(refused[LOCATION], "/zh/account?auth=failed");
        assert!(!refused.get_all(SET_COOKIE).iter().any(|cookie| cookie
            .to_str()
            .unwrap()
            .starts_with("__Host-chrono-session=")));
        assert_eq!(
            a.store
                .grants()
                .await
                .unwrap()
                .count_documents(doc! {})
                .await
                .unwrap(),
            0
        );
    }
    *overrides.lock().unwrap() = json!({});
    assert_eq!(posts.load(Ordering::SeqCst), 3);
    b.nyxid(&a).await.unwrap().forget_keys();
    let (_, reply, _) = call(&a, M::GET, &path, h, Value::Null).await;
    assert_eq!(reply["location"], "/zh/account");
    assert_eq!(reads.load(Ordering::SeqCst), 3);
    assert_eq!(posts.load(Ordering::SeqCst), 4);
    let session = reply
        .get_all(SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap())
        .find(|s| s.starts_with("__Host-chrono-session="))
        .unwrap();
    assert!(session.contains("HttpOnly") && session.contains("Secure"));
    let mut h = HeaderMap::new();
    h.insert(
        "cookie",
        session.split(';').next().unwrap().parse().unwrap(),
    );
    h.insert("origin", ORIGIN.parse().unwrap());
    assert_eq!(
        expect(&a, M::GET, "/api/auth/nyxid/session", &h, Value::Null, 200).await["user"]
            ["subject"],
        "alice"
    );
    let db = a.store.grants().await.unwrap();
    let rec = db
        .find_one(doc! {"subject":"alice"})
        .await
        .unwrap()
        .unwrap();
    assert!(!rec
        .to_string()
        .contains(&grant("https://identity.example", "alice")));
    assert_eq!(
        expect(
            &a,
            M::GET,
            "/api/v1/discussions/context",
            &h,
            Value::Null,
            200
        )
        .await["organizations"][0]["role"],
        "admin"
    );
    let row = expect(
        &a,
        M::POST,
        "/api/v1/threads",
        &h,
        json!({"title":"org","body":"internal","ownerType":"organization","orgId":"org"}),
        201,
    )
    .await;
    let path = format!("/api/v1/threads/{}", row["thread"]["id"].as_str().unwrap());
    *role.lock().unwrap() = "viewer".into();
    let p = expect(&a, M::GET, &path, &h, Value::Null, 200).await;
    assert_eq!(p["thread"]["permissions"]["comment"], false);
    *role.lock().unwrap() = "revoked".into();
    expect(&a, M::GET, &path, &h, Value::Null, 404).await;
    expect(&a, M::POST, "/api/auth/nyxid/logout", &h, Value::Null, 200).await;
    assert!(db
        .find_one(doc! {"subject":"alice"})
        .await
        .unwrap()
        .is_none());
    a.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn hosted_setup_uses_personal_connections_and_checks_the_provider_handoff() {
    let mut app = mongo_app().await;
    let keys = Arc::new(Mutex::new(json!([])));
    let read_status = Arc::new(Mutex::new((StatusCode::OK, StatusCode::OK)));
    let connect_response = Arc::new(Mutex::new((
        StatusCode::OK,
        "https://nyxid.ai/connect/nyx_clk_fixture",
    )));
    let posts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let routes = Router::new().route("/keys",get(jwks))
        .route(
            "/oauth/userinfo",
            get(|h: HeaderMap| async move {
                assert_eq!(h["authorization"], format!("Bearer {}",grant("https://issuer.example","alice")));
                Json(json!({"sub":"alice"}))
            }),
        )
        .route(
            "/api/v1/keys",
            get({
                let keys = keys.clone();
                let read_status = read_status.clone();
                move |h: HeaderMap| {
                    let rows = keys.lock().unwrap().clone();
                    let status = read_status.lock().unwrap().0;
                    async move {
                        assert_eq!(h["authorization"], format!("Bearer {}",grant("https://issuer.example","alice")));
                        (status, Json(json!({"keys":rows})))
                    }
                }
            }),
        )
        .route(
            "/api/v1/catalog/studio",
            get({
                let read_status = read_status.clone();
                move || {
                    let status = read_status.lock().unwrap().1;
                    async move { (status, Json(setup_catalog())) }
                }
            }),
        )
        .route(
            "/api/v1/connect-links",
            post({
                let response = connect_response.clone();
                let posts = posts.clone();
                move |h: HeaderMap, Json(input): Json<Value>| {
                    posts.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let (status, url) = *response.lock().unwrap();
                    async move {
                        assert_eq!(h["authorization"], format!("Bearer {}",grant("https://issuer.example","alice")));
                        assert_eq!(input, json!({"service_slug":"studio"}));
                        (status, Json(json!({"id":"link","expires_at":"2026-12-28T12:00:00Z","connect_url":url})))
                    }
                }
            }),
        );
    let upstream = MockServer::start(routes).await;
    let state = Arc::get_mut(&mut app).unwrap();
    state.org_base = upstream.url.clone();
    use_provider(state, &upstream.url);
    state.config.agent_service = Some(catalog::AgentService {
        id: "studio-id".into(),
        catalog_slug: Some("studio".into()),
    });
    let cipher = state.browser.as_ref().unwrap().seal(
        "grant:alice:grant-id",
        grant("https://issuer.example", "alice"),
        now() + 600,
    );
    state.store.grants().await.unwrap().insert_one(doc!{"_id":"grant-id","subject":"alice","ciphertext":cipher,"expiresAt":DateTime::from_millis((now()+600) as i64*1000)}).await.unwrap();
    let setup = || async {
        let mut req = Request::post("/api/auth/nyxid/service")
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from("subject=alice&lang=zh"))
            .unwrap();
        req.headers_mut()
            .extend(browser(&app, "alice", Some("grant-id".into())));
        let response = router(app.clone())
            .await
            .unwrap()
            .oneshot(req)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        response.headers()["location"].to_str().unwrap().to_owned()
    };
    let mut connection = setup_connection();
    *keys.lock().unwrap() = json!([connection]);
    assert_eq!(
        setup().await,
        "https://nyxid.ai/keys?tab=nyxid&action=setup-agent&service=mine"
    );
    connection["is_active"] = json!(false);
    *keys.lock().unwrap() = json!([connection]);
    assert_eq!(
        setup().await,
        "https://nyxid.ai/keys/services/catalog:studio-id"
    );
    connection["catalog_service_id"] = json!("different-id");
    *keys.lock().unwrap() = json!([connection]);
    assert_eq!(setup().await, "/zh/account?auth=serviceUnavailable");
    assert_eq!(posts.load(std::sync::atomic::Ordering::Relaxed), 0);
    connection["catalog_service_id"] = json!("studio-id");
    connection["is_active"] = json!(true);
    connection["credential_source"] = organization_source();
    *keys.lock().unwrap() = json!([connection]);
    assert_eq!(setup().await, "https://nyxid.ai/connect/nyx_clk_fixture");
    *connect_response.lock().unwrap() = (StatusCode::FORBIDDEN, "");
    assert_eq!(setup().await, "/zh/account?auth=serviceUnavailable");
    *connect_response.lock().unwrap() = (
        StatusCode::OK,
        "https://other.example/connect/nyx_clk_wrong",
    );
    assert_eq!(setup().await, "/zh/account?auth=serviceUnavailable");
    assert_eq!(posts.load(std::sync::atomic::Ordering::Relaxed), 3);
    // Only 200 may be read. A complete answer with another success status changes nothing.
    *connect_response.lock().unwrap() = (
        StatusCode::CREATED,
        "https://nyxid.ai/connect/nyx_clk_fixture",
    );
    assert_eq!(setup().await, "/zh/account?auth=serviceUnavailable");
    assert_eq!(posts.load(std::sync::atomic::Ordering::Relaxed), 4);
    for status in [
        (StatusCode::PARTIAL_CONTENT, StatusCode::OK),
        (StatusCode::OK, StatusCode::CREATED),
    ] {
        *read_status.lock().unwrap() = status;
        assert_eq!(setup().await, "/zh/account?auth=serviceUnavailable");
        assert_eq!(posts.load(std::sync::atomic::Ordering::Relaxed), 4);
    }
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn discussions_persist_and_guard_visibility_and_pagination() {
    let a = mongo_app().await;
    let alice = browser(&a, "alice", None);
    let bob = browser(&a, "bob", None);
    let guest = HeaderMap::new();
    let row = expect(
        &a,
        M::POST,
        "/api/v1/threads",
        &alice,
        json!({"title":"hello","body":"first","ownerType":"personal"}),
        201,
    )
    .await;
    let thread = &row["thread"];
    assert!(thread["createdAt"].as_str().is_some());
    let path = format!("/api/v1/threads/{}", thread["id"].as_str().unwrap());
    let replies = format!("{path}/comments");
    expect(&a, M::GET, &path, &bob, Value::Null, 404).await;
    let edit = json!({"visibility":"public","expectedVisibility":"private"});
    let reply = json!({"body":"private reply","expectedVisibility":"private"});
    let (publish, post) = tokio::join!(
        call(&a, M::PATCH, &path, alice.clone(), edit.clone()),
        call(&a, M::POST, &replies, alice.clone(), reply)
    );
    assert!(matches!(
        (publish.0.as_u16(), post.0.as_u16()),
        (200, 409) | (409, 201)
    ));
    if post.0 == StatusCode::CREATED {
        let id = post.2["comment"]["id"].as_str().unwrap();
        expect(
            &a,
            M::DELETE,
            &format!("{replies}/{id}"),
            &alice,
            Value::Null,
            204,
        )
        .await;
        expect(&a, M::PATCH, &path, &alice, edit, 200).await;
    }
    expect(
        &a,
        M::PATCH,
        &path,
        &alice,
        json!({"body":"private edit","expectedVisibility":"private"}),
        409,
    )
    .await;
    expect(
        &a,
        M::POST,
        &replies,
        &alice,
        json!({"body":"stale","expectedVisibility":"private"}),
        409,
    )
    .await;
    for (method, target, input) in [
        (
            M::POST,
            "/api/v1/threads",
            json!({"ownerType":"personal","title":"学".repeat(161),"body":"ok"}),
        ),
        (
            M::PATCH,
            path.as_str(),
            json!({"title":null,"expectedVisibility":"public"}),
        ),
        (
            M::PATCH,
            path.as_str(),
            json!({"expectedVisibility":"public","body":"  \t"}),
        ),
        (
            M::POST,
            replies.as_str(),
            json!({"expectedVisibility":"public","body":"学".repeat(2001)}),
        ),
        (
            M::POST,
            replies.as_str(),
            json!({"expectedVisibility":"public","body":"text\u{7f}"}),
        ),
    ] {
        let rejected = expect(&a, method, target, &alice, input, 400).await;
        assert_eq!(rejected["error"], "invalid_input");
    }
    let title = "学".repeat(160);
    let boundary = expect(
        &a,
        M::PATCH,
        &path,
        &alice,
        json!({"title":title,"expectedVisibility":"public"}),
        200,
    )
    .await;
    assert_eq!(boundary["thread"]["title"], title);

    let mut ids = std::collections::HashSet::new();
    for i in 0..22 {
        let response = expect(
            &a,
            M::POST,
            &replies,
            &bob,
            json!({"body":i.to_string(),"expectedVisibility":"public"}),
            201,
        )
        .await;
        ids.insert(response["comment"]["id"].as_str().unwrap().to_owned());
    }
    let items = expect(&a, M::GET, &replies, &guest, Value::Null, 200).await;
    let first = items["comments"].as_array().unwrap();
    assert_eq!(first.len(), 20);
    let next = expect(
        &a,
        M::GET,
        &format!("{replies}?before={}", items["nextCursor"].as_str().unwrap()),
        &guest,
        Value::Null,
        200,
    )
    .await;
    for r in first.iter().chain(next["comments"].as_array().unwrap()) {
        assert!(ids.remove(r["id"].as_str().unwrap()));
    }
    assert!(ids.is_empty());
    assert!(next["nextCursor"].is_null());
    let comment = format!("{replies}/{}", first[0]["id"].as_str().unwrap());
    expect(
        &a,
        M::PATCH,
        &comment,
        &alice,
        json!({"body":"other","expectedVisibility":"public"}),
        403,
    )
    .await;
    expect(
        &a,
        M::PATCH,
        &comment,
        &bob,
        json!({"body":"updated","expectedVisibility":"public"}),
        200,
    )
    .await;
    expect(&a, M::DELETE, &comment, &alice, Value::Null, 204).await;
    let mut e = settings();
    e.insert("MONGODB_DATABASE".into(), a.store.db.name().into());
    e.insert(
        "MONGODB_URI".into(),
        std::env::var("TEST_MONGODB_URI").unwrap(),
    );
    let restarted = Application::new(defaults(), &e).await.unwrap();
    assert_eq!(
        expect(&restarted, M::GET, &path, &guest, Value::Null, 200).await["thread"]["commentCount"],
        21
    );
    let feed = expect(
        &restarted,
        M::GET,
        "/api/v1/threads?space=public",
        &guest,
        Value::Null,
        200,
    )
    .await;
    assert_eq!(feed["threads"][0]["id"], thread["id"]);
    assert!(feed["threads"][0].get("body").is_none());
    expect(&a, M::DELETE, &path, &alice, Value::Null, 204).await;
    expect(&a, M::GET, &path, &guest, Value::Null, 404).await;
    a.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn organization_admin_edits_the_policy_used_for_comment_moderation() {
    let mut app = mongo_app().await;
    const ISSUER: &str = "https://issuer.example";
    let routes = Router::new().route("/keys",get(jwks))
        .route("/oauth/userinfo", get(|h: HeaderMap| async move {
            Json(json!({"sub":if h["authorization"] == format!("Bearer {}", grant(ISSUER,"alice")) {"alice"} else {"bob"}}))
        }))
        .route("/api/v1/orgs/{id}/authorization", get(|axum::extract::Path(id): axum::extract::Path<String>, h: HeaderMap| async move {
            let role = if h["authorization"] == format!("Bearer {}", grant(ISSUER,"alice")) { "admin" } else { "member" };
            org_authorization(&id, role)
        }));
    let server = MockServer::start(routes).await;
    let state = Arc::get_mut(&mut app).unwrap();
    state.org_base = server.url.clone();
    use_provider(state, &server.url);
    state.organization_id = Some("team".into());
    for subject in ["alice", "bob"] {
        let exp = now() + 600;
        let ciphertext = state.browser.as_ref().unwrap().seal(
            &format!("grant:{subject}:{subject}"),
            grant(ISSUER, subject),
            exp,
        );
        state
            .store
            .grants()
            .await
            .unwrap()
            .insert_one(doc! {
                "_id":subject, "subject":subject, "ciphertext":ciphertext,
                "expiresAt":DateTime::from_millis(exp as i64 * 1000)
            })
            .await
            .unwrap();
    }
    let alice = browser(&app, "alice", Some("alice".into()));
    let bob = browser(&app, "bob", Some("bob".into()));
    let settings_path = "/api/v1/admin/permissions";
    expect(
        &app,
        M::GET,
        settings_path,
        &HeaderMap::new(),
        Value::Null,
        401,
    )
    .await;
    expect(&app, M::GET, settings_path, &bob, Value::Null, 403).await;
    let defaults = expect(&app, M::GET, settings_path, &alice, Value::Null, 200).await;
    assert_eq!(defaults["organizationId"], "team");
    assert_eq!(defaults["currentRole"], "admin");
    assert_eq!(defaults["revision"], 0);
    assert_eq!(defaults["actions"][0]["roles"], json!(["admin"]));
    assert_eq!(defaults["actions"][0]["overridden"], false);
    let edit = json!({"organizationId":"team","action":"discussion.moderate-comments","roles":["member"],"subject":"alice","revision":0});
    let mut wrong_origin = alice.clone();
    wrong_origin.insert("origin", "https://other.example".parse().unwrap());
    expect(
        &app,
        M::PUT,
        settings_path,
        &wrong_origin,
        edit.clone(),
        403,
    )
    .await;
    expect(&app, M::PUT, settings_path, &bob, edit.clone(), 403).await;
    for (field, invalid, status) in [
        ("subject", json!("bob"), 409),
        ("organizationId", json!("another-team"), 409),
        ("action", json!("unknown"), 400),
        ("roles", json!(["owner"]), 400),
        ("roles", json!(["admin", "admin"]), 400),
    ] {
        let mut bad = edit.clone();
        bad[field] = invalid;
        expect(&app, M::PUT, settings_path, &alice, bad, status).await;
    }

    // Bob can read both organizations. Neither membership grants default moderation.
    let mut comments = Vec::new();
    for org in ["team", "another-team"] {
        let thread = expect(
            &app,
            M::POST,
            "/api/v1/threads",
            &alice,
            json!({"ownerType":"organization","orgId":org,"title":"Notice","body":"Meeting"}),
            201,
        )
        .await;
        let path = format!(
            "/api/v1/threads/{}/comments",
            thread["thread"]["id"].as_str().unwrap()
        );
        let reply = expect(
            &app,
            M::POST,
            &path,
            &alice,
            json!({"expectedVisibility":"internal","body":"Reply"}),
            201,
        )
        .await;
        let id = reply["comment"]["id"].as_str().unwrap();
        let item = format!("{path}/{id}");
        expect(&app, M::DELETE, &item, &bob, Value::Null, 403).await;
        comments.push((path, item));
    }
    // Two administrators submitting the same initial version cannot overwrite each other.
    let (first, second) = tokio::join!(
        call(&app, M::PUT, settings_path, alice.clone(), edit.clone()),
        call(&app, M::PUT, settings_path, alice.clone(), edit.clone())
    );
    let mut statuses = [first.0.as_u16(), second.0.as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200, 409]);
    let saved = expect(&app, M::GET, settings_path, &alice, Value::Null, 200).await;
    assert_eq!(saved["revision"], 1);
    assert_eq!(saved["actions"][0]["roles"], json!(["member"]));
    assert_eq!(saved["actions"][0]["overridden"], true);
    let list = expect(&app, M::GET, &comments[0].0, &bob, Value::Null, 200).await;
    assert_eq!(list["comments"][0]["permissions"]["delete"], true);
    expect(&app, M::DELETE, &comments[1].1, &bob, Value::Null, 403).await;
    expect(&app, M::DELETE, &comments[0].1, &bob, Value::Null, 204).await;

    let mut change = edit;
    change["roles"] = json!([]);
    change["revision"] = json!(1);
    let none = expect(&app, M::PUT, settings_path, &alice, change.clone(), 200).await;
    assert_eq!(none["actions"][0]["roles"], json!([]));
    assert_eq!(none["actions"][0]["overridden"], true);
    change["roles"] = Value::Null;
    expect(&app, M::PUT, settings_path, &alice, change.clone(), 409).await;
    change["revision"] = json!(2);
    let reset = expect(&app, M::PUT, settings_path, &alice, change, 200).await;
    assert_eq!(reset["actions"], defaults["actions"]);
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn organization_service_accounts_are_granted_per_registered_action() {
    use crate::permissions::{Action, Principal};

    const READ: Action = Action::legacy("read", &["viewer"], true);
    const WRITE: Action = Action::legacy("write", &["admin"], true);
    const FRESH: Action = Action::new("fresh");
    const SERVICE: &str = "fixture";
    const SUBJECT: &str = "2e8fd33f-d76d-46ef-86bb-fe79b7b598c5";
    const FOREIGN: &str = "0705a6af-3cc5-44c4-8f39-3b334e590c1f";
    const PATH: &str = "/api/v1/admin/permissions";
    const ISSUER: &str = "https://issuer.example";
    fn admin_credential(h: &HeaderMap) -> bool {
        let auth = &h["authorization"];
        *auth == format!("Bearer {}", grant(ISSUER, "administrator"))
            || *auth == forwarded(ISSUER, "administrator", "agent-token")
            || *auth == forwarded(ISSUER, "administrator", "viewer-token")
    }
    let profile = Arc::new(Mutex::new(json!({"sub": SUBJECT})));
    let upstream = MockServer::start(Router::new()
        .route("/keys", get(jwks))
        .route("/oauth/userinfo", get({
            let profile = profile.clone();
            move |h: HeaderMap| {
                let value = if admin_credential(&h) {
                    json!({"sub": "administrator"})
                } else {
                    profile.lock().unwrap().clone()
                };
                async move { Json(value) }
            }
        }))
        .route("/api/v1/orgs/{org}/authorization", get(|axum::extract::Path(org): axum::extract::Path<String>, h: HeaderMap| async move {
            assert!(admin_credential(&h));
            let role = if h["authorization"] == forwarded(ISSUER,"administrator","viewer-token") { "viewer" } else { "admin" };
            org_authorization(&org,role)
        }))
        .route("/api/v1/admin/service-accounts/{id}", get(|axum::extract::Path(id): axum::extract::Path<String>, h: HeaderMap| async move {
            assert_eq!(h["authorization"], format!("Bearer {}",grant(ISSUER, "administrator")));
            service_account(&id, if id == SUBJECT {"local"} else {"other"})
        }))
    ).await;
    let mut env = settings();
    env.insert(
        "MONGODB_URI".into(),
        std::env::var("TEST_MONGODB_URI").unwrap(),
    );
    env.insert(
        "MONGODB_DATABASE".into(),
        format!("template_machine_policy_{}", ObjectId::new()),
    );
    env.insert("NYXID_ORG_ID".into(), "local".into());
    env.insert("NYXID_SERVICE_ID".into(), SERVICE.into());
    env.insert("NYXID_JWT_ISSUER".into(), ISSUER.into());
    env.insert("NYXID_JWT_AUDIENCE".into(), ORIGIN.into());
    env.insert(
        "NYXID_JWKS_URL".into(),
        "https://issuer.example/keys".into(),
    );
    let mut app = Application::new(defaults(), &env).await.unwrap();
    let state = Arc::get_mut(&mut app).unwrap();
    state.actions = vec![
        &READ,
        &WRITE,
        &permissions::CREATE_THREAD,
        &permissions::MODERATE_COMMENTS,
        &FRESH,
    ];
    state.org_base = upstream.url.clone();
    state
        .identity
        .test_key_url(upstream.url.join("keys").unwrap());
    // Model a previously stored policy which has no machine-grant field.
    state
        .store
        .db
        .collection::<mongodb::bson::Document>("organizationPermissions")
        .insert_one(doc! {"_id":"local", "revision": 1_i64, "overrides": [{"action":permissions::CREATE_THREAD.id,"roles":["admin"]},{"action":permissions::MODERATE_COMMENTS.id,"roles":["admin"]}]})
        .await
        .unwrap();
    let config = app.browser.as_ref().unwrap();
    config
        .provider
        .set(Provider {
            issuer: ISSUER.into(),
            authorization_endpoint: upstream.url.join("authorize").unwrap(),
            token_endpoint: upstream.url.join("token").unwrap(),
            jwks_uri: upstream.url.join("keys").unwrap(),
            introspection_endpoint: None,
        })
        .ok()
        .unwrap();
    let expires = now() + 600;
    app.store
        .grants()
        .await
        .unwrap()
        .insert_one(doc! {
            "_id": "grant", "subject": "administrator",
            "ciphertext": config.seal("grant:administrator:grant", grant(ISSUER,"administrator"), expires),
            "expiresAt": DateTime::from_millis(expires as i64 * 1000),
        })
        .await
        .unwrap();
    let admin = browser(&app, "administrator", Some("grant".into()));
    let old = expect(&app, M::GET, PATH, &admin, Value::Null, 200).await;
    assert_eq!(old["actions"][0]["serviceAccountScope"], "fixture:read");
    assert_eq!(old["actions"][1]["serviceAccountSubjects"], json!([]));
    assert_eq!(
        old["actions"][2]["serviceAccountScope"],
        "fixture:discussion.create-thread"
    );
    assert_eq!(old["actions"][2]["agentRoles"], json!(["admin"]));
    assert_eq!(old["actions"][3]["agentRoles"], json!([]));
    assert_eq!(old["actions"][4]["serviceAccountScope"], "fixture:fresh");
    assert_eq!(old["actions"][4]["roles"], json!([]));
    assert_eq!(old["actions"][4]["agentRoles"], json!([]));
    assert_eq!(old["actions"][4]["serviceAccountSubjects"], json!([]));
    assert_eq!(old["actions"][0]["roles"], json!(["viewer"]));

    let edit = |action: &str, revision: i64, subjects: Value| {
        json!({
            "organizationId": "local", "subject": "administrator", "revision": revision,
            "action": action, "roles": null, "serviceAccountSubjects": subjects,
            "proxyCondition": {"permissions": ["workflow.approved"]},
        })
    };
    expect(
        &app,
        M::PUT,
        PATH,
        &admin,
        edit(READ.id, 1, json!([FOREIGN])),
        400,
    )
    .await;
    expect(
        &app,
        M::PUT,
        PATH,
        &admin,
        edit("unknown", 1, json!([SUBJECT])),
        400,
    )
    .await;
    let granted = expect(
        &app,
        M::PUT,
        PATH,
        &admin,
        edit(WRITE.id, 1, json!([SUBJECT])),
        200,
    )
    .await;
    assert_eq!(
        granted["actions"][1]["serviceAccountSubjects"],
        json!([SUBJECT])
    );
    expect(
        &app,
        M::PUT,
        PATH,
        &admin,
        edit(READ.id, 1, json!([SUBJECT])),
        409,
    )
    .await;
    let mut token_claims = json!({"iss": ISSUER,"aud": ISSUER,"sub": SUBJECT,
        "scope": "fixture:read fixture:write proxy", "exp": expires, "token_type": "access", "sa":true,
        "iat":now(), "jti":"service", "sgen":1});
    let bearer = |claims: &Value| {
        let mut headers = HeaderMap::new();
        headers.insert(
            "authorization",
            format!("Bearer {}", signed(claims)).parse().unwrap(),
        );
        headers
    };
    let mut proxy_account = bearer(&token_claims);
    proxy_account.insert(
        "x-nyxid-identity-token",
        signed(&json!({
            "iss":ISSUER, "aud":ORIGIN, "sub":SUBJECT, "exp":now()+60, "iat":now(),
            "jti":"proxy-service", "nyx_service_id":SERVICE, "principal_kind":"service_account",
        }))
        .parse()
        .unwrap(),
    );
    let account = action_actor(&app, &proxy_account, &M::POST, Some(&WRITE))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(account.kind, "proxy");
    assert!(account.verified_token(&app).await.unwrap().expose() == signed(&token_claims));
    token_claims["permissions"] = json!(["workflow.approved"]);
    let headers = bearer(&token_claims);
    async fn check(app: &App, headers: &HeaderMap, action: &Action) -> Result<bool> {
        let actor = action_actor(app, headers, &M::POST, Some(action))
            .await?
            .ok_or(LOGIN)?;
        assert_eq!(actor.kind, "service_account");
        permissions::allowed(
            app,
            "local",
            Principal::ServiceAccount(&actor.user.subject),
            action,
            actor.permission_claims.as_ref(),
        )
        .await
    }
    // A token-supplied claim cannot replace the current UserInfo response.
    assert!(!check(&app, &headers, &WRITE).await.unwrap());
    *profile.lock().unwrap() = json!({"sub": SUBJECT,"permissions":["workflow.approved"]});
    assert!(check(&app, &headers, &WRITE).await.unwrap());
    assert!(!check(&app, &headers, &READ).await.unwrap());
    token_claims["scope"] = json!("fixture:read");
    assert_eq!(
        check(&app, &bearer(&token_claims), &WRITE)
            .await
            .unwrap_err()
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        action_actor(&app, &headers, &M::POST, None)
            .await
            .err()
            .unwrap()
            .0,
        StatusCode::UNAUTHORIZED
    );
    expect(
        &app,
        M::PUT,
        PATH,
        &admin,
        edit(WRITE.id, 2, json!([])),
        200,
    )
    .await;
    assert!(!check(&app, &headers, &WRITE).await.unwrap());
    let create =
        |org| json!({"ownerType":"organization","orgId":org,"title":"Notice","body":"Meeting"});
    let mine = create("local");
    let thread_path = "/api/v1/threads";
    let proxy_for = |token: &str| {
        let mut headers = HeaderMap::new();
        headers.insert(
            "authorization",
            forwarded(ISSUER, "administrator", token).parse().unwrap(),
        );
        headers.insert(
            "x-nyxid-identity-token",
            signed(&json!({
                "iss":ISSUER,"aud":ORIGIN,"sub":"administrator","exp":now()+60,"iat":now(),
                "jti":ObjectId::new().to_string(),"nyx_service_id":SERVICE,
            }))
            .parse()
            .unwrap(),
        );
        headers
    };
    let proxy = || proxy_for("agent-token");
    token_claims["scope"] = json!("fixture:discussion.create-thread");
    let creator = bearer(&token_claims);
    token_claims["scope"] = json!("fixture:discussion.moderate-comments");
    let moderator = bearer(&token_claims);
    expect(&app, M::POST, thread_path, &creator, mine.clone(), 403).await;

    let saved = expect(
        &app,
        M::PUT,
        PATH,
        &admin,
        json!({
            "organizationId":"local", "subject":"administrator","revision":3,
            "action":permissions::CREATE_THREAD.id, "roles":[], "serviceAccountSubjects":[SUBJECT],
        }),
        200,
    )
    .await;
    assert_eq!(saved["actions"][2]["roles"], json!([]));
    assert_eq!(saved["actions"][2]["agentRoles"], json!(["admin"]));
    expect(&app, M::POST, thread_path, &admin, mine.clone(), 403).await;
    expect(&app, M::POST, thread_path, &proxy(), mine.clone(), 201).await;
    expect(&app, M::POST, thread_path, &creator, create("other"), 403).await;
    expect(
        &app,
        M::POST,
        thread_path,
        &creator,
        json!({
            "ownerType":"personal","title":"Notice","body":"Meeting",
        }),
        403,
    )
    .await;
    let mut public = mine.clone();
    public["visibility"] = json!("public");
    expect(&app, M::POST, thread_path, &creator, public, 403).await;
    let new = expect(&app, M::POST, thread_path, &creator, mine, 201).await;
    assert_eq!(new["thread"]["author"]["subject"], SUBJECT);
    assert_eq!(new["thread"]["permissions"]["edit"], false);
    let foreign = expect(&app, M::POST, thread_path, &admin, create("other"), 201).await;
    let item = |row: &Value| format!("{thread_path}/{}", row["thread"]["id"].as_str().unwrap());
    let local_item = item(&new);
    let foreign_item = item(&foreign);
    expect(
        &app,
        M::PATCH,
        &local_item,
        &creator,
        json!({"title":"Changed"}),
        401,
    )
    .await;
    expect(
        &app,
        M::POST,
        &format!("{local_item}/comments"),
        &creator,
        json!({"body":"Reply"}),
        401,
    )
    .await;
    async fn add_reply(app: &App, admin: &HeaderMap, item: &str) -> String {
        let list = format!("{item}/comments");
        let comment = expect(
            app,
            M::POST,
            &list,
            admin,
            json!({"expectedVisibility":"internal","body":"Reply"}),
            201,
        )
        .await;
        format!("{list}/{}", comment["comment"]["id"].as_str().unwrap())
    }
    let first = add_reply(&app, &admin, &local_item).await;
    let second = add_reply(&app, &admin, &local_item).await;
    let outside = add_reply(&app, &admin, &foreign_item).await;
    expect(&app, M::DELETE, &first, &proxy(), Value::Null, 403).await;
    expect(&app, M::DELETE, &first, &moderator, Value::Null, 403).await;

    expect(&app, M::PUT,PATH,&admin,json!({
        "organizationId":"local", "subject":"administrator","revision":4,
        "action":permissions::MODERATE_COMMENTS.id,"agentRoles":["admin"],"serviceAccountSubjects":[SUBJECT],
    }),200).await;
    expect(&app, M::DELETE, &first, &creator, Value::Null, 403).await;
    expect(&app, M::DELETE, &outside, &moderator, Value::Null, 404).await;
    expect(&app, M::DELETE, &first, &proxy(), Value::Null, 204).await;
    expect(&app, M::DELETE, &second, &moderator, Value::Null, 204).await;
    expect(&app, M::PUT,PATH,&admin,json!({
        "organizationId":"local", "subject":"administrator","revision":5,
        "action":permissions::MODERATE_COMMENTS.id,"agentRoles":null,"serviceAccountSubjects":[],
    }),200).await;
    let revoked = add_reply(&app, &admin, &local_item).await;
    expect(&app, M::DELETE, &revoked, &proxy(), Value::Null, 403).await;
    expect(&app, M::DELETE, &revoked, &moderator, Value::Null, 403).await;
    let viewer = || proxy_for("viewer-token");
    expect(&app, M::POST, thread_path, &viewer(), create("local"), 403).await;
    expect(
        &app,
        M::PUT,
        PATH,
        &admin,
        json!({
            "organizationId":"local","subject":"administrator","revision":6,
            "action":permissions::CREATE_THREAD.id,"roles":["viewer"],"agentRoles":["viewer"],
        }),
        200,
    )
    .await;
    let created = expect(&app, M::POST, thread_path, &viewer(), create("local"), 201).await;
    assert_eq!(created["thread"]["permissions"]["changeVisibility"], false);
    assert_eq!(created["thread"]["permissions"]["edit"], false);
    assert_eq!(created["thread"]["permissions"]["comment"], false);
    let mut public = create("local");
    public["visibility"] = json!("public");
    expect(&app, M::POST, thread_path, &viewer(), public, 403).await;
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn organization_proxy_admin_changes_only_one_verified_service_account_grant() {
    use axum::extract::Path;

    const ACTION: permissions::Action =
        permissions::Action::legacy("fixture.publish", &["admin"], true);
    const OTHER_ACTION: permissions::Action =
        permissions::Action::legacy("fixture.review", &["admin"], true);
    const ORG: &str = "1094cd5a-824b-4bd2-a412-7dec27837752";
    const CUSTOM: &str = "687d98de-1795-4d59-a009-3250863ebedb";
    const PERSON: &str = "c22978dc-3e07-4261-9f09-37de3752d92a";
    const TARGET: &str = "2e8fd33f-d76d-46ef-86bb-fe79b7b598c5";
    const EXISTING: &str = "0705a6af-3cc5-44c4-8f39-3b334e590c1f";
    const FOREIGN: &str = "ad429e7a-8477-49ca-8505-5b90b9ed4256";
    const ISSUER: &str = "https://nyx-api.chrono-ai.fun";
    const IDENTITY_ISSUER: &str = "https://auth.nyxid.ai";
    let profile = Arc::new(Mutex::new(("person", true)));
    let membership = Arc::new(Mutex::new(("admin", Value::Null)));
    let upstream = MockServer::start(
        Router::new()
            .route("/keys", get(jwks))
            .route("/oauth/userinfo", get(|headers: HeaderMap| async move {
                assert_eq!(headers["authorization"], format!("Bearer {}", grant(ISSUER,PERSON)));
                Json(json!({"sub":PERSON}))
            }))
            .route("/api/v1/orgs/{org}/authorization", get(|Path(org): Path<String>, headers: HeaderMap| async move {
                assert_eq!(org, ORG);
                assert_eq!(headers["authorization"], format!("Bearer {}", grant(ISSUER,PERSON)));
                org_authorization(ORG, "admin")
            }))
            .route("/api/v1/users/me", get({
                let profile = profile.clone();
                move |headers: HeaderMap| {
                    let (kind, active) = *profile.lock().unwrap();
                    async move {
                        assert!(headers["authorization"].to_str().unwrap().starts_with("Bearer ey"));
                        Json(json!({"id":PERSON,"user_type":kind,"is_active":active,
                            "email":"person@example.test","email_verified":true,"mfa_enabled":true,"has_password":false,
                            "is_admin":false,"is_operator":false,"role":"user","created_at":"then","updated_at":"now",
                            "capabilities":{"billing_available":false,"create_feature_flags":false,"enabled_features":[],
                                "manage_all_feature_flags":false,"manage_catalog":false,"manage_credit_grants":false,
                                "manage_tools":false,"read_admin_usage":false,"read_feature_flags":false},
                            "profile_config":{"analytics":{"prompt_seen":false},"onboarding":{},
                                "security":{"skip_mfa_for_approved_sign_ins":false}}}))
                    }
                }
            }))
            .route("/api/v1/orgs/{org}/members/{subject}/authorization", get({
                let membership = membership.clone();
                move |Path((org, subject)): Path<(String, String)>, headers: HeaderMap| {
                    let (role, revoked_at) = membership.lock().unwrap().clone();
                    async move {
                        assert_eq!(org, ORG);
                        assert!(headers["authorization"].to_str().unwrap().starts_with("Bearer ey"));
                        if subject != PERSON {
                            return StatusCode::NOT_FOUND.into_response();
                        }
                        Json(json!({"membership_id":"m","user_id":PERSON,"role":role,"revoked_at":revoked_at,
                            "scope_source":"role","allowed_service_ids":null,"effective_allowed_service_ids":[],"created_at":"then"})).into_response()
                    }
                }
            }))
            .route("/api/v1/admin/service-accounts/{subject}", get(|Path(subject): Path<String>, headers: HeaderMap| async move {
                assert_eq!(headers["authorization"], format!("Bearer {}", grant(ISSUER,PERSON)));
                let owner = if subject == TARGET { ORG } else { FOREIGN };
                service_account(&subject,owner)
            })),
    ).await;
    let mut env = settings();
    env.insert("NYXID_ORG_ID".into(), ORG.into());
    env.insert(
        "MONGODB_URI".into(),
        std::env::var("TEST_MONGODB_URI").unwrap(),
    );
    env.insert(
        "MONGODB_DATABASE".into(),
        format!("machine_grant_manager_{}", ObjectId::new()),
    );
    let action_path = |action: &permissions::Action, subject: &str| {
        format!(
            "/api/v1/admin/permissions/actions/{}/service-accounts/{subject}",
            action.id
        )
    };
    let path = action_path(&ACTION, TARGET);
    let mut disabled = Application::new(defaults(), &env).await.unwrap();
    Arc::get_mut(&mut disabled).unwrap().actions = vec![&ACTION];
    expect(
        &disabled,
        M::GET,
        &path,
        &HeaderMap::new(),
        Value::Null,
        404,
    )
    .await;

    env.insert("NYXID_SERVICE_ID".into(), CUSTOM.into());
    env.insert("NYXID_JWT_ISSUER".into(), IDENTITY_ISSUER.into());
    env.insert("NYXID_JWT_AUDIENCE".into(), ORIGIN.into());
    env.insert(
        "NYXID_JWKS_URL".into(),
        "https://issuer.example/keys".into(),
    );
    let mut app = Application::new(defaults(), &env).await.unwrap();
    let state = Arc::get_mut(&mut app).unwrap();
    state.actions = vec![&ACTION, &OTHER_ACTION];
    state.org_base = upstream.url.clone();
    state
        .identity
        .test_key_url(upstream.url.join("keys").unwrap());
    let config = app.browser.as_ref().unwrap();
    assert!(config
        .provider
        .set(Provider {
            issuer: ISSUER.into(),
            authorization_endpoint: upstream.url.join("authorize").unwrap(),
            token_endpoint: upstream.url.join("token").unwrap(),
            jwks_uri: upstream.url.join("keys").unwrap(),
            introspection_endpoint: None,
        })
        .is_ok());
    let expires = now() + 600;
    app.store
        .grants()
        .await
        .unwrap()
        .insert_one(doc! {
            "_id":"grant", "subject":PERSON,
            "ciphertext":config.seal(&format!("grant:{PERSON}:grant"), grant(ISSUER,PERSON), expires),
            "expiresAt":DateTime::from_millis(expires as i64 * 1000),
        })
        .await
        .unwrap();
    app.store
        .db
        .collection::<mongodb::bson::Document>("organizationPermissions")
        .insert_one(doc! {
            "_id":ORG,
            "revision":1_i64,
            "overrides":[],
            "agent_key_grant_managers":{ (ACTION.id): [FOREIGN] },
            "service_accounts":{ (ACTION.id): [EXISTING], (OTHER_ACTION.id): [TARGET] },
        })
        .await
        .unwrap();

    let proof = |service: &str, subject: &str, delegated: &str, scope: &str| {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-nyxid-identity-token",
            signed(&json!({
                "iss":IDENTITY_ISSUER,"aud":ORIGIN,"sub":subject,"exp":now()+60,"iat":now(),
                "jti":ObjectId::new().to_string(),"nyx_service_id":service,
            }))
            .parse()
            .unwrap(),
        );
        headers.insert("x-nyxid-delegation-token",signed(&json!({
            "iss":ISSUER,"aud":ISSUER,"sub":delegated,"exp":now()+60,"iat":now(),
            "token_type":"access","delegated":true,"delegation_origin":"service","act":{"sub":"studio"},"scope":scope,
        })).parse().unwrap());
        headers
    };
    let proxy = || proof(CUSTOM, PERSON, PERSON, "account:read");
    let mut bearer = HeaderMap::new();
    for token in [
        "nyx_raw_agent_key".to_owned(),
        signed(
            &json!({"iss":ISSUER,"aud":ISSUER,"sub":TARGET,"sa":true,"exp":expires,"token_type":"access"}),
        ),
    ] {
        bearer.insert("authorization", format!("Bearer {token}").parse().unwrap());
        expect(&app, M::GET, &path, &bearer, Value::Null, 401).await;
    }
    let mut missing = proxy();
    missing.remove("x-nyxid-delegation-token");
    expect(&app, M::GET, &path, &missing, Value::Null, 401).await;
    for (headers, status) in [
        (proof(FOREIGN, PERSON, PERSON, "account:read"), 401),
        (proof(CUSTOM, PERSON, PERSON, "account:read proxy"), 403),
        (proof(CUSTOM, ORG, ORG, "account:read"), 403),
        (proof(CUSTOM, PERSON, ORG, "account:read"), 403),
    ] {
        expect(&app, M::GET, &path, &headers, Value::Null, status).await;
    }
    for (kind, active) in [("org", true), ("person", false)] {
        *profile.lock().unwrap() = (kind, active);
        expect(&app, M::GET, &path, &proxy(), Value::Null, 403).await;
    }
    *profile.lock().unwrap() = ("person", true);
    for (role, revoked_at) in [
        ("member", Value::Null),
        ("admin", json!("2026-07-01T00:00:00Z")),
    ] {
        *membership.lock().unwrap() = (role, revoked_at);
        expect(&app, M::GET, &path, &proxy(), Value::Null, 403).await;
    }
    *membership.lock().unwrap() = ("admin", Value::Null);

    let reusable = proxy();
    assert_eq!(
        expect(&app, M::GET, &path, &reusable, Value::Null, 200).await,
        json!({"revision":1,"allowed":false})
    );
    expect(&app, M::GET, &path, &reusable, Value::Null, 401).await;
    expect(
        &app,
        M::PUT,
        &path,
        &proxy(),
        json!({"revision":1,"allowed":true}),
        403,
    )
    .await;

    let admin = browser(&app, PERSON, Some("grant".into()));
    let browser_policy = "/api/v1/admin/permissions";
    let register = |revision, account| {
        json!({
            "organizationId":ORG,"subject":PERSON,"revision":revision,"action":ACTION.id,
            "roles":["admin"],"proxyCondition":{"roles":["release"]},"verifiedServiceAccountSubjects":[account],
        })
    };
    expect(
        &app,
        M::PUT,
        browser_policy,
        &admin,
        register(1, FOREIGN),
        400,
    )
    .await;
    let configured = expect(
        &app,
        M::PUT,
        browser_policy,
        &admin,
        register(1, TARGET),
        200,
    )
    .await;
    assert_eq!(configured["revision"], 2);
    assert_eq!(
        configured["actions"][0]["serviceAccountSubjects"],
        json!([EXISTING])
    );
    assert_eq!(
        configured["actions"][0]["verifiedServiceAccountSubjects"],
        json!([TARGET])
    );

    // A candidate registered before a change of discovery address keeps the previous issuer.
    let registrations = app
        .store
        .db
        .collection::<mongodb::bson::Document>("organizationPermissions");
    let registered = async |issuer: &str| {
        registrations
            .update_one(
                doc! {"_id": ORG},
                doc! {"$set": {
                    "verified_service_accounts":{(ACTION.id):{(TARGET):issuer}}
                }},
            )
            .await
            .unwrap();
    };
    registered("https://third.example").await;
    expect(
        &app,
        M::PUT,
        &path,
        &proxy(),
        json!({"revision":2,"allowed":true}),
        403,
    )
    .await;
    registered(IDENTITY_ISSUER).await;
    for (previous, allowed, revision) in [(2, true, 3), (3, false, 4), (4, true, 5), (5, true, 5)] {
        assert_eq!(
            expect(
                &app,
                M::PUT,
                &path,
                &proxy(),
                json!({"revision":previous,"allowed":allowed}),
                200
            )
            .await,
            json!({"revision":revision,"allowed":allowed})
        );
        assert_eq!(
            expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await,
            json!({"revision":revision,"allowed":allowed})
        );
    }
    expect(
        &app,
        M::PUT,
        &path,
        &proxy(),
        json!({"revision":2,"allowed":false}),
        409,
    )
    .await;
    for other in [
        action_path(&ACTION, EXISTING),
        action_path(&OTHER_ACTION, TARGET),
    ] {
        assert_eq!(
            expect(&app, M::GET, &other, &proxy(), Value::Null, 200).await,
            json!({"revision":5,"allowed":true})
        );
    }
    let unregistered = action_path(&ACTION, EXISTING);
    assert_eq!(
        expect(
            &app,
            M::PUT,
            &unregistered,
            &proxy(),
            json!({"revision":5,"allowed":false}),
            200
        )
        .await,
        json!({"revision":6,"allowed":false})
    );
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
async fn request_latency_groups_only_safe_route_and_method_values() {
    use std::io::{self, Write};
    use summer::tracing::instrument::WithSubscriber;

    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);

    impl Write for Capture {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let service = router(
        Application::new(defaults(), &Settings::new())
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    let output = Capture::default();
    let writer = output.clone();
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_writer(move || writer.clone())
        .finish();
    async {
        let mut ids = std::collections::HashSet::new();
        for (method, path, route, logged_method, status) in [
            ("GET", "/api/app?private-query", "/api/app", "GET", 200),
            ("GET", "/api/app?private-query", "/api/app", "GET", 200),
            (
                "GET",
                "/api/v1/threads/private-id",
                "/api/v1/threads/{thread}",
                "GET",
                401,
            ),
            ("PRIVATE", "/private-path", "unmatched", "OTHER", 404),
            ("POST", "/api/app", "/api/app", "POST", 405),
            ("GET", "/api/healthz", "/api/healthz", "GET", 200),
        ] {
            output.0.lock().unwrap().clear();
            let request = Request::builder()
                .method(method)
                .uri(path)
                .header("authorization", "private-token")
                .header("cookie", "session=private-cookie")
                .header("x-request-id", "private-incoming-id")
                .body(Body::empty())
                .unwrap();
            let response = service.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status().as_u16(), status);
            let id = response.headers()["x-request-id"].to_str().unwrap();
            assert!(!id.is_empty() && id != "private-incoming-id");
            assert!(ids.insert(id.to_owned()));
            assert_eq!(response.headers()["cache-control"], "no-store");
            assert_eq!(response.headers()["referrer-policy"], "no-referrer");
            assert_eq!(response.headers()["x-content-type-options"], "nosniff");
            let raw = String::from_utf8(output.0.lock().unwrap().clone()).unwrap();
            assert!(!raw.to_lowercase().contains("private"), "{raw}");
            let events: Vec<Value> = raw
                .lines()
                .map(|line| serde_json::from_str::<Value>(line).unwrap())
                .filter(|v| v["fields"]["event"] == "http_request")
                .collect();
            if route == "/api/healthz" {
                assert!(events.is_empty(), "{raw}");
            } else {
                assert_eq!(events.len(), 1, "{raw}");
                let fields = &events[0]["fields"];
                assert_eq!(fields["request_id"], id);
                assert_eq!(fields["route"], route);
                assert_eq!(fields["method"], logged_method);
                assert_eq!(fields["status"], status);
                assert!(fields["duration_ms"]
                    .as_f64()
                    .is_some_and(|duration| duration >= 0.0));
            }
        }
    }
    .with_subscriber(subscriber)
    .await;
}

#[tokio::test]
async fn architecture_tabs_receive_connection_snapshots() {
    use futures_util::StreamExt;
    use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

    type ClientSocket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;
    async fn count(client: &mut ClientSocket, expected: usize) {
        let frame = tokio::time::timeout(Duration::from_secs(3), client.next())
            .await
            .expect("timed out waiting for snapshot")
            .unwrap()
            .unwrap();
        let snapshot: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
        assert_eq!(snapshot, json!({"connections": expected}));
    }

    let app = Application::new(defaults(), &Settings::new())
        .await
        .unwrap();
    let server = MockServer::start(router(app).await.unwrap()).await;
    let url = format!(
        "ws://{}/api/v1/live/connections",
        server.url.socket_addrs(|| None).unwrap()[0]
    );
    let (mut first, _) = connect_async(&url).await.unwrap();
    count(&mut first, 1).await;
    let (mut second, _) = connect_async(&url).await.unwrap();
    count(&mut second, 2).await;
    count(&mut first, 2).await;
    second.close(None).await.unwrap();
    count(&mut first, 1).await;
    let (mut reconnected, _) = connect_async(&url).await.unwrap();
    count(&mut reconnected, 2).await;
    count(&mut first, 2).await;
    drop(reconnected);
    count(&mut first, 1).await;
    first.close(None).await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn workspace_feed_reports_reply_activity_only_inside_the_authorized_space() {
    let app = mongo_app().await;
    let mut env = settings();
    env.insert(
        "MONGODB_URI".into(),
        std::env::var("TEST_MONGODB_URI").unwrap(),
    );
    env.insert("MONGODB_DATABASE".into(), app.store.db.name().into());
    let mut config = defaults();
    config["modules"] = json!({"activity": true});
    let enabled = Application::new(config, &env).await.unwrap();
    let alice = browser(&app, "alice", None);
    let bob = browser(&app, "bob", None);
    let feed = "/api/v1/threads?space=personal";
    let thread = expect(
        &app,
        M::POST,
        "/api/v1/threads",
        &alice,
        json!({"title":"Update","ownerType":"personal","body":"confidential"}),
        201,
    )
    .await;
    let path = format!(
        "/api/v1/threads/{}/comments",
        thread["thread"]["id"].as_str().unwrap()
    );
    let previous = expect(&enabled, M::GET, feed, &alice, Value::Null, 200).await;
    assert!(previous["threads"][0].get("lastReplyAt").is_none());
    let reply = expect(
        &app,
        M::POST,
        &path,
        &alice,
        json!({"body":"private reply","expectedVisibility":"private"}),
        201,
    )
    .await;
    let page = expect(&enabled, M::GET, feed, &alice, Value::Null, 200).await;
    let row = &page["threads"][0];
    assert_eq!(row["lastReplyAt"], reply["comment"]["updatedAt"]);
    assert!(row["lastReplyAt"].is_string());
    assert_eq!(row["commentCount"], 1);
    for key in ["comments", "body"] {
        assert!(row.get(key).is_none());
    }
    assert_eq!(
        expect(&enabled, M::GET, feed, &bob, Value::Null, 200).await["threads"],
        json!([])
    );
    expect(&enabled, M::GET, feed, &HeaderMap::new(), Value::Null, 401).await;
    assert!(
        expect(&app, M::GET, feed, &alice, Value::Null, 200).await["threads"][0]
            .get("lastReplyAt")
            .is_none()
    );
}

#[path = "reports.rs"]
mod reports;

#[tokio::test]
#[ignore = "requires TEST_REDIS_URL and TEST_MONGODB_URI"]
async fn summer_shares_the_configured_clients_without_changing_the_claim_provider() {
    use redis::aio::ConnectionManager;
    use summer_web::extractor::Component;
    type Db = mongodb::Database;
    let db_name = format!("shared_{}", ObjectId::new());
    let mut env = Settings::from([
        ("MONGODB_DATABASE".into(), db_name.clone()),
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        ),
        ("REDIS_URL".into(), std::env::var("TEST_REDIS_URL").unwrap()),
    ]);
    if let Ok(path) = std::env::var("TEST_REDIS_CA_FILE") {
        env.insert("REDIS_CA_FILE".into(), path);
    }
    let app = Application::new(defaults(), &env).await.unwrap();
    let mut direct = app.store.redis.clone().unwrap();
    let id: i64 = redis::cmd("CLIENT")
        .arg("ID")
        .query_async(&mut direct)
        .await
        .unwrap();
    let probe =
        Router::new().route(
            "/",
            get(
                |Component(db): Component<Db>,
                 Component(mut redis): Component<ConnectionManager>| async move {
                    let seen: i64 = redis::cmd("CLIENT")
                        .arg("ID")
                        .query_async(&mut redis)
                        .await
                        .unwrap();
                    redis::cmd("SET")
                        .arg(db.name())
                        .arg(seen)
                        .arg("EX")
                        .arg(30)
                        .query_async::<()>(&mut redis)
                        .await
                        .unwrap();
                    db.collection::<mongodb::bson::Document>("probe")
                        .insert_one(doc! {"_id":seen})
                        .await
                        .unwrap();
                    StatusCode::NO_CONTENT
                },
            ),
        );
    let response = crate::mount(app.clone(), probe)
        .await
        .unwrap()
        .oneshot(Request::new(Body::empty()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let from_cache: i64 = redis::cmd("GETDEL")
        .arg(&db_name)
        .query_async(&mut direct)
        .await
        .unwrap();
    assert_eq!(id, from_cache);
    assert!(app
        .store
        .db
        .collection::<mongodb::bson::Document>("probe")
        .find_one(doc! {"_id":id})
        .await
        .unwrap()
        .is_some());
    let guard = crate::replay::ReplayGuard::new(&app.store, &env).unwrap();
    guard
        .claim(&doc! {"issuer":"probe"}, "single", now() + 60)
        .await
        .unwrap();
    assert_eq!(
        app.store
            .db
            .collection::<mongodb::bson::Document>("nyxAssertionClaims")
            .count_documents(doc! {})
            .await
            .unwrap(),
        1
    );
    app.store.db.drop().await.unwrap();
}
