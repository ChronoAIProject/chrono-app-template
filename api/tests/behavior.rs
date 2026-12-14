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
    let info = pkcs8::PrivateKeyInfo::try_from(der.as_ref()).unwrap();
    jsonwebtoken::EncodingKey::from_rsa_der(info.private_key)
});
fn signed(claims: &Value) -> String {
    signed_with_kid(claims, "test")
}
pub(crate) fn signed_with_kid(claims: &Value, kid: &str) -> String {
    let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
    header.kid = Some(kid.into());
    jsonwebtoken::encode(&header, claims, &SIGNER).unwrap()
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

struct MockServer {
    url: Url,
    task: tokio::task::JoinHandle<()>,
}
impl MockServer {
    async fn start(routes: Router) -> Self {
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
pub(crate) async fn jwks() -> Json<Value> {
    let mut key =
        jsonwebtoken::jwk::Jwk::from_encoding_key(&SIGNER, jsonwebtoken::Algorithm::RS256).unwrap();
    key.common.key_id = Some("test".into());
    Json(json!({"keys":[key]}))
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
    let calls = Arc::new(AtomicUsize::new(0));
    let identity_calls = Arc::new(AtomicUsize::new(0));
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
                                Some("delegated-admin")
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
                    let sub = if h["authorization"] == "Bearer bob-member" {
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
                    let active = h["authorization"] != "Bearer disabled";
                    Json(json!({"id":"alice","is_active":active}))
                }),
            )
            .route(
                "/api/v1/orgs/org/authorization",
                get(|h: HeaderMap| async move {
                    let role = match h["authorization"].to_str().unwrap() {
                        "Bearer delegated-admin" => "admin",
                        "Bearer member-token" | "Bearer bob-member" => "member",
                        "Bearer viewer-token" => "viewer",
                        _ => panic!("unexpected role credential"),
                    };
                    Json(json!({"id":"org","your_role":role}))
                }),
            )
            .layer(axum::middleware::from_fn({
                let calls = calls.clone();
                move |req, next: axum::middleware::Next| {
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
        h.insert("x-nyxid-delegation-token", token.parse().unwrap());
        expect(&a, M::POST, "/api/v1/threads", &h, publish.clone(), status).await;
    }
    let forwarded = |subject, token| {
        let mut h = fresh(subject);
        h.insert("authorization", format!("Bearer {token}").parse().unwrap());
        h
    };
    let internal =
        json!({"ownerType":"organization","orgId":"org","title":"internal","body":"text"});
    expect(
        &a,
        M::POST,
        "/api/v1/threads",
        &forwarded("alice", "member-token"),
        internal.clone(),
        201,
    )
    .await;
    expect(
        &a,
        M::POST,
        "/api/v1/threads",
        &forwarded("alice", "viewer-token"),
        internal.clone(),
        403,
    )
    .await;
    expect(
        &a,
        M::POST,
        "/api/v1/threads",
        &forwarded("bob", "member-token"),
        internal,
        401,
    )
    .await;
    // Drive the policy through its browser editor and send signed requests to the actual create route.
    let exp = now() + 600;
    let browser_grant =
        a.browser
            .as_ref()
            .unwrap()
            .seal("grant:alice:operator", "delegated-admin", exp);
    a.store
        .grants()
        .await
        .unwrap()
        .insert_one(doc! {
            "_id":"operator", "subject":"alice", "ciphertext":browser_grant,
            "expiresAt": DateTime::from_millis((exp * 1000) as i64)
        })
        .await
        .unwrap();
    let administrator = browser(&a, "alice", Some("operator".into()));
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
        h.insert("authorization", format!("Bearer {token}").parse().unwrap());
        h
    };
    let make_proxy =
        |field: &str, items: Value, token: &str| signed_fields(json!({(field):items}), token);
    let options = "/api/v1/admin/permissions/claim-options";
    expect(&a, M::GET, options, &HeaderMap::new(), Value::Null, 401).await;
    expect(&a, M::GET, options, &fresh("alice"), Value::Null, 403).await;
    assert_eq!(identity_calls.load(Ordering::SeqCst), 0);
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
    assert_eq!(send(forwarded("alice", "member-token")).await, 201);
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
            (json!("reviewers"), 403),
            (json!(["reviewers", 1]), 403),
            (Value::Null, 403),
        ] {
            let before = calls.load(Ordering::SeqCst);
            assert_eq!(send(make_proxy(field, items, "member-token")).await, status);
            assert_eq!(calls.load(Ordering::SeqCst) - before, baseline);
        }
        assert_eq!(
            send(make_proxy(field, json!(["reviewers"]), "viewer-token")).await,
            403
        );
        assert_eq!(send(forwarded("alice", "member-token")).await, 403);
        // Independent subjects share the same membership role. Their signed attributes decide the result.
        assert_eq!(
            send(make_proxy(field, json!(["guests"]), "bob-member")).await,
            403
        );
        assert_eq!(
            send(make_proxy(field, json!(["reviewers"]), "bob-member")).await,
            201
        );
        // The issuer does not transmit a Key ID. Fresh assertions with identical evidence agree.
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
            403,
        ),
    ] {
        let before = calls.load(Ordering::SeqCst);
        assert_eq!(send(signed_fields(fields, "member-token")).await, status);
        assert_eq!(calls.load(Ordering::SeqCst) - before, baseline);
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
    assert_eq!(send(forwarded("alice", "member-token")).await, 201);
    a.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn oidc_login_pkce_org_roles_and_logout() {
    let mut a = mongo_app().await;
    let params = Arc::new(Mutex::new(HashMap::<String, String>::new()));
    let role = Arc::new(Mutex::new("admin".to_owned()));
    let routes=Router::new().route("/keys",get(jwks)).route("/token",post({
   let params=params.clone();move|Form(form):Form<HashMap<String,String>>|{let params=params.clone();async move{
       let p=params.lock().unwrap();assert_eq!(form["client_secret"],"test-client-secret");assert_eq!(form["code"],"fixture");
       assert_eq!(B64.encode(digest::digest(&digest::SHA256,form["code_verifier"].as_bytes())),p["code_challenge"]);
       let claims=json!({"iss":"https://identity.example","aud":"client","sub":"alice","exp":now()+600,"iat":now(),"nonce":p["nonce"]});
       Json(json!({"token_type":"Bearer","access_token":"test-access","id_token":signed(&claims),"expires_in":300}))
   }}})).route("/oauth/userinfo",get(|h:HeaderMap|async move{assert_eq!(h["authorization"],"Bearer test-access");Json(json!({"sub":"alice"}))}))
   .route("/api/v1/orgs",get(||async{Json(json!({"orgs":[{"id":"org","slug":"Team","your_role":"admin"}]}))}))
   .route("/api/v1/orgs/org/authorization",get({let role=role.clone();move||{let r=role.lock().unwrap().clone();async move{if r=="revoked"{return StatusCode::FORBIDDEN.into_response()}Json(json!({"id":"org","your_role":r})).into_response()}}}));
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
    let (_, reply, _) = call(&a, M::GET, &path, h, Value::Null).await;
    assert_eq!(reply["location"], "/zh/account");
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
    assert!(!rec.to_string().contains("test-access"));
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
    let connect_response = Arc::new(Mutex::new((
        StatusCode::OK,
        "https://nyxid.ai/connect/nyx_clk_fixture",
    )));
    let posts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let routes = Router::new()
        .route(
            "/oauth/userinfo",
            get(|h: HeaderMap| async move {
                assert_eq!(h["authorization"], "Bearer person-token");
                Json(json!({"sub":"alice"}))
            }),
        )
        .route(
            "/api/v1/keys",
            get({
                let keys = keys.clone();
                move |h: HeaderMap| {
                    let rows = keys.lock().unwrap().clone();
                    async move {
                        assert_eq!(h["authorization"], "Bearer person-token");
                        Json(json!({"keys":rows}))
                    }
                }
            }),
        )
        .route(
            "/api/v1/catalog/studio",
            get(|| async { Json(json!({"slug":"studio","base_url":ORIGIN})) }),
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
                        assert_eq!(h["authorization"], "Bearer person-token");
                        assert_eq!(input, json!({"service_slug":"studio"}));
                        (status, Json(json!({"connect_url":url})))
                    }
                }
            }),
        );
    let upstream = MockServer::start(routes).await;
    let state = Arc::get_mut(&mut app).unwrap();
    state.org_base = upstream.url.clone();
    state.config.agent_service = Some(catalog::AgentService {
        id: "studio-id".into(),
        catalog_slug: Some("studio".into()),
    });
    let cipher =
        state
            .browser
            .as_ref()
            .unwrap()
            .seal("grant:alice:grant-id", "person-token", now() + 600);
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
    let mut connection = json!({"id":"mine","catalog_service_id":"studio-id","catalog_service_slug":"studio","is_active":true,"credential_source":{"type":"personal"}});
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
    connection["credential_source"] = json!({"type":"org"});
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
    let routes = Router::new()
        .route("/oauth/userinfo", get(|h: HeaderMap| async move {
            Json(json!({"sub":h["authorization"].to_str().unwrap().strip_prefix("Bearer ").unwrap()}))
        }))
        .route("/api/v1/orgs/{id}/authorization", get(|axum::extract::Path(id): axum::extract::Path<String>, h: HeaderMap| async move {
            let role = if h["authorization"] == "Bearer alice" { "admin" } else { "member" };
            Json(json!({"id":id,"your_role":role}))
        }));
    let server = MockServer::start(routes).await;
    let state = Arc::get_mut(&mut app).unwrap();
    state.org_base = server.url.clone();
    state.organization_id = Some("team".into());
    for subject in ["alice", "bob"] {
        let exp = now() + 600;
        let ciphertext = state.browser.as_ref().unwrap().seal(
            &format!("grant:{subject}:{subject}"),
            subject,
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
    let profile = Arc::new(Mutex::new(json!({"sub": SUBJECT})));
    let upstream = MockServer::start(Router::new()
        .route("/keys", get(jwks))
        .route("/oauth/userinfo", get({
            let profile = profile.clone();
            move |h: HeaderMap| {
                let value = if matches!(h["authorization"].to_str().unwrap(), "Bearer browser-token" | "Bearer agent-token" | "Bearer viewer-token") {
                    json!({"sub": "administrator"})
                } else {
                    profile.lock().unwrap().clone()
                };
                async move { Json(value) }
            }
        }))
        .route("/api/v1/orgs/{org}/authorization", get(|axum::extract::Path(org): axum::extract::Path<String>, h: HeaderMap| async move {
            assert!(matches!(h["authorization"].to_str().unwrap(), "Bearer browser-token" | "Bearer agent-token" | "Bearer viewer-token"));
            let role = if h["authorization"] == "Bearer viewer-token" { "viewer" } else { "admin" };
            Json(json!({"id": org, "your_role": role}))
        }))
        .route("/api/v1/admin/service-accounts/{id}", get(|axum::extract::Path(id): axum::extract::Path<String>, h: HeaderMap| async move {
            assert_eq!(h["authorization"], "Bearer browser-token");
            Json(json!({"id": id, "owner_id": if id == SUBJECT {"local"} else {"other"}, "purpose": "general", "is_active": true}))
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
    state.actions = &[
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
            "ciphertext": config.seal("grant:administrator:grant", "browser-token", expires),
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
        "scope": "fixture:read fixture:write", "exp": expires, "token_type": "access", "sa":true,
        "permissions":["workflow.approved"]});
    let bearer = |claims: &Value| {
        let mut headers = HeaderMap::new();
        headers.insert(
            "authorization",
            format!("Bearer {}", signed(claims)).parse().unwrap(),
        );
        headers
    };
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
        headers.insert("authorization", format!("Bearer {token}").parse().unwrap());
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
    const ISSUER: &str = "https://issuer.example";
    let profile = Arc::new(Mutex::new(("person", true)));
    let membership = Arc::new(Mutex::new(("admin", Value::Null)));
    let upstream = MockServer::start(
        Router::new()
            .route("/keys", get(jwks))
            .route("/oauth/userinfo", get(|headers: HeaderMap| async move {
                assert_eq!(headers["authorization"], "Bearer browser-token");
                Json(json!({"sub":PERSON}))
            }))
            .route("/api/v1/orgs/{org}/authorization", get(|Path(org): Path<String>, headers: HeaderMap| async move {
                assert_eq!(org, ORG);
                assert_eq!(headers["authorization"], "Bearer browser-token");
                Json(json!({"id":ORG,"your_role":"admin"}))
            }))
            .route("/api/v1/users/me", get({
                let profile = profile.clone();
                move |headers: HeaderMap| {
                    let (kind, active) = *profile.lock().unwrap();
                    async move {
                        assert!(headers["authorization"].to_str().unwrap().starts_with("Bearer ey"));
                        Json(json!({"id":PERSON,"user_type":kind,"is_active":active}))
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
                        Json(json!({"user_id":PERSON,"role":role,"revoked_at":revoked_at})).into_response()
                    }
                }
            }))
            .route("/api/v1/admin/service-accounts/{subject}", get(|Path(subject): Path<String>, headers: HeaderMap| async move {
                assert_eq!(headers["authorization"], "Bearer browser-token");
                let owner = if subject == TARGET { ORG } else { FOREIGN };
                Json(json!({"id":subject,"owner_id":owner,"purpose":"general","is_active":true}))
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
    Arc::get_mut(&mut disabled).unwrap().actions = &[&ACTION];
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
    env.insert("NYXID_JWT_ISSUER".into(), ISSUER.into());
    env.insert("NYXID_JWT_AUDIENCE".into(), ORIGIN.into());
    env.insert(
        "NYXID_JWKS_URL".into(),
        "https://issuer.example/keys".into(),
    );
    let mut app = Application::new(defaults(), &env).await.unwrap();
    let state = Arc::get_mut(&mut app).unwrap();
    state.actions = &[&ACTION, &OTHER_ACTION];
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
            "ciphertext":config.seal(&format!("grant:{PERSON}:grant"), "browser-token", expires),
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

    let proof =
        |service: &str, subject: &str, delegated: &str, scope: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(
                "x-nyxid-identity-token",
                signed(&json!({
                    "iss":ISSUER,"aud":ORIGIN,"sub":subject,"exp":now()+60,"iat":now(),
                    "jti":ObjectId::new().to_string(),"nyx_service_id":service,
                }))
                .parse()
                .unwrap(),
            );
            headers.insert("x-nyxid-delegation-token",signed(&json!({
            "iss":ISSUER,"aud":ISSUER,"sub":delegated,"exp":now()+60,"iat":now(),
            "token_type":"access","delegated":true,"delegation_origin":"service","scope":scope,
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
        for (method, path, route, logged_method, status) in [
            ("GET", "/api/app?private-query", "/api/app", "GET", 200),
            (
                "GET",
                "/api/v1/threads/private-id",
                "/api/v1/threads/{thread}",
                "GET",
                401,
            ),
            ("PRIVATE", "/private-path", "unmatched", "OTHER", 404),
            ("GET", "/api/healthz", "/api/healthz", "GET", 200),
        ] {
            output.0.lock().unwrap().clear();
            let request = Request::builder()
                .method(method)
                .uri(path)
                .header("authorization", "private-token")
                .body(Body::empty())
                .unwrap();
            let response = service.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status().as_u16(), status);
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
