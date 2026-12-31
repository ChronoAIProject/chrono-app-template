mod access_policy;
mod auth;
mod auth_policy;
mod catalog;
mod config_policy;
mod discussions;
mod identity;
mod pagination;
mod permissions;
mod presence;
mod replay;
mod replay_bridge;
mod runtime_policy;
mod store;
mod tasks;

use axum::{
    extract::{MatchedPath, Request, State},
    http::{HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    env,
    error::Error,
    sync::Arc,
    time::{Duration, Instant},
};

use summer::plugin::MutableComponentRegistry;
use summer_web::WebConfigurator;

type Settings = HashMap<String, String>;
type App = Arc<Application>;
type Result<T> = std::result::Result<T, ApiError>;
#[derive(Debug, Clone, Copy)]
struct ApiError(StatusCode, &'static str);
impl IntoResponse for ApiError {
    // verus-boundary a86b33d73e8498951824ce61c89f95eb3cb39433bb69f8cb2e11ce005eba586b Serializes the ApiError status and code through Axum's IntoResponse.
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error":self.1}))).into_response()
    }
}
impl From<mongodb::error::Error> for ApiError {
    // verus-boundary 76e2c66456d598eca836e0700d702d10b3470494ce8310e0271806a6ff96a413 Maps a MongoDB driver error to the public database_unavailable HTTP response.
    fn from(_: mongodb::error::Error) -> Self {
        Self(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
    }
}
// verus-boundary 8f48ea9d61661d07f50de2a73363ac566f3d7c5cf42e5dcc017d91b474252e6c Encodes the supplied validation diagnostic as an Axum HTTP 400 response.
fn invalid(code: &'static str) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, code)
}
// verus-boundary 56a3692b88507de4c8b6be0edbcc2e5288912aa8e570a98cb9d99d4f335489c3 Decode the already authorized JSON object and run the validator field rules, mapping either failure to the route's established error.
fn validated<'a, T: serde::Deserialize<'a> + validator::Validate>(input: &'a Value) -> Result<T> {
    let fields = T::deserialize(input).map_err(|_| invalid("invalid_input"))?;
    fields.validate().map_err(|_| invalid("invalid_input"))?;
    Ok(fields)
}

const MISSING: ApiError = ApiError(StatusCode::NOT_FOUND, "not_found");
const DENIED: ApiError = ApiError(StatusCode::FORBIDDEN, "forbidden");
const CHANGED: ApiError = ApiError(StatusCode::CONFLICT, "visibility_conflict");
const LOGIN: ApiError = ApiError(StatusCode::UNAUTHORIZED, "sign_in_required");
const METHOD: ApiError = ApiError(StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed");
struct Application {
    config: catalog::AppConfig,
    spec: Value,
    store: store::Store,
    identity: identity::Verifier,
    browser: Option<auth::Browser>,
    org_base: url::Url,
    management: tokio::sync::OnceCell<nyxid_api::Client>,
    organization_id: Option<String>,
    actions: Vec<&'static permissions::Action>,
    policy_cache: permissions::PolicyCache,
    presence: kameo::actor::ActorRef<presence::Presence>,
    stream_shutdown: tokio::sync::watch::Sender<bool>,
    http: reqwest::Client,
}
impl Application {
    // verus-boundary a47938d148773df223638681baf0280e24d4a6578b0d75a33b1613cc71de8072 Reads environment and typed URLs, applies public_service to the configured issuer and organization_config to the origin and organization ID, and constructs the authenticated HTTP client, stores, actors and registered actions using task_configuration and task_module.
    async fn new(config: Value, env: &Settings) -> std::result::Result<App, Box<dyn Error>> {
        let mut config = catalog::AppConfig::parse(config, env)?;
        let agent_service = catalog::AgentService::from_settings(env)?;
        // The account links and bundled widget use the hosted NyxID console.
        config.agent_service = runtime_policy::public_service(
            env.get("NYXID_JWT_ISSUER")
                .map(|issuer| auth_policy::public_issuer(issuer)),
            agent_service.as_ref(),
        )
        .cloned();
        let spec = catalog::document(&config);
        let http = reqwest::Client::builder();
        // Keep the public WebPKI roots independently of the host's trust store.
        #[cfg(not(feature = "lab-ca"))]
        let http = {
            let roots =
                rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            let tls = rustls::ClientConfig::builder_with_provider(
                rustls::crypto::aws_lc_rs::default_provider().into(),
            )
            .with_safe_default_protocol_versions()?
            .with_root_certificates(roots)
            .with_no_client_auth();
            http.tls_backend_preconfigured(tls)
        };
        // The isolated HTTPS fixture gets a dedicated build with a mounted public CA.
        #[cfg(feature = "lab-ca")]
        let http = http.tls_certs_only([reqwest::Certificate::from_pem(&std::fs::read(
            "/trust/ca.crt",
        )?)?]);
        let http = http
            .retry(reqwest::retry::never())
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(8))
            .build()?;
        let browser = auth::Browser::new(env)?;
        let base = env.get("NYXID_BASE_URL").cloned().unwrap_or_else(|| {
            browser.as_ref().map_or("https://api.nyxid.ai".into(), |b| {
                b.discovery.origin().ascii_serialization()
            })
        });
        let org_base = identity::endpoint(&base, identity::LOCAL_CLUSTER)?;
        let organization_id = env
            .get("NYXID_ORG_ID")
            .filter(|org| !org.is_empty())
            .cloned();
        use runtime_policy::OrganizationConfig;
        match runtime_policy::organization_config(
            org_base.path() == "/",
            organization_id.as_deref().map(auth::org_id),
        ) {
            OrganizationConfig::Ready => {}
            OrganizationConfig::InvalidOrigin => {
                return Err("NYXID_BASE_URL must be an origin".into())
            }
            OrganizationConfig::InvalidOrganization => return Err("invalid NYXID_ORG_ID".into()),
        }
        if let Some(m) = &config.modules {
            if !config_policy::task_configuration(
                m.tasks,
                m.approvals,
                m.costs,
                organization_id.is_some(),
            ) {
                return Err(
                    "approvals and costs require tasks, and tasks require NYXID_ORG_ID".into(),
                );
            }
        }
        let mut actions = permissions::ACTIONS.to_vec();
        if config.tasks_enabled() {
            actions.push(&permissions::DISCUSSION_REPORT);
        }
        let store = store::Store::new(env).await?;
        let identity = identity::Verifier::new(env, &store, agent_service.as_ref())?;
        Ok(Arc::new(Self {
            config,
            spec,
            http,
            browser,
            org_base,
            management: Default::default(),
            organization_id,
            actions,
            policy_cache: Default::default(),
            presence: presence::Presence::start(),
            stream_shutdown: tokio::sync::watch::Sender::new(false),
            identity,
            store,
        }))
    }
}
// verus-boundary c5fc9ba09fc24c77b6fe03038dc28fd9980194c2281b14371d1dc9fb8643ed91 Declares the Tokio task-local handle for the server-generated HTTP request ID.
fn http_request_id() -> &'static tokio::task::LocalKey<String> {
    tokio::task_local! { static ID: String; }
    &ID
}

// verus-boundary 8f5728c4c95ffcdee711831f571ea019d6ff416ee807c84886e65ca8afeb504e Reads the matched Axum path, bounded method label, HTTP status and elapsed time; record_latency selects completed requests for the tracing sink.
async fn request_latency(request: Request, next: Next) -> Response {
    let start = Instant::now();
    // Keep user-provided method tokens and unmatched paths out of the group keys.
    let method = request.method().clone();
    let method = match method.as_str() {
        known @ ("GET" | "HEAD" | "POST" | "PUT" | "DELETE" | "PATCH" | "OPTIONS" | "CONNECT"
        | "TRACE") => known,
        _ => "OTHER",
    };
    let matched = request.extensions().get::<MatchedPath>().cloned();
    let route = matched.as_ref().map_or("unmatched", MatchedPath::as_str);
    let request_id = mongodb::bson::Uuid::new().to_string();
    let mut response = http_request_id()
        .scope(request_id.clone(), next.run(request))
        .await;
    response
        .headers_mut()
        .insert("x-request-id", request_id.parse().expect("ASCII UUID"));
    let status = response.status();
    if runtime_policy::record_latency(route == "/api/healthz", status.as_u16()) {
        summer::tracing::info!(
            event = "http_request",
            %request_id,
            method,
            route,
            status = status.as_u16(),
            duration_ms = start.elapsed().as_secs_f64() * 1000.0
        );
    }
    response
}

// verus-boundary f729c3e422bcdb5b8026872f099c9a7d8a1644b13cd1ae3bb742f6871f29d126 Registers Axum routes including verified task_module opt-in, middleware and fixed response headers for Summer.
async fn router(app: App) -> std::result::Result<Router, Box<dyn Error>> {
    // Login and logout must remain reachable even when the old session is invalid.
    let browser = Router::new()
        .route("/api/auth/nyxid/login", get(auth::login))
        .route(auth::AUTHORIZE_PATH, get(auth::authorize))
        .route("/api/auth/nyxid/callback", get(auth::callback))
        .route("/api/auth/nyxid/logout", post(auth::logout));
    let operations = Router::new()
        .route("/api/auth/nyxid/session", get(auth::session))
        .route("/api/auth/nyxid/service", post(auth::service_setup::start))
        .merge(discussions::routes())
        .merge(permissions::routes());
    let operations = if app.config.tasks_enabled() {
        operations.merge(tasks::routes())
    } else {
        operations
    };
    let routes = catalog::routes()
        .route("/api/v1/live/connections", get(presence::upgrade))
        .merge(browser)
        .merge(operations)
        .fallback(|| async { MISSING })
        .method_not_allowed_fallback(|| async { METHOD })
        .layer(axum::middleware::map_response(
            |mut r: Response| async move {
                for (k, v) in [
                    ("cache-control", "no-store"),
                    ("x-content-type-options", "nosniff"),
                    ("referrer-policy", "no-referrer"),
                ] {
                    r.headers_mut().insert(k, v.parse().unwrap());
                }
                r
            },
        ))
        .layer(axum::middleware::from_fn(request_latency))
        .with_state(app.clone());
    mount(app, routes).await
}

// verus-boundary c02e114ffb7468bb3f10b066d1a01a6a5b1afe54cda8f1b3fb455c5ab2360d22 Registers the same MongoDB pool and optional nonblocking Redis manager used by the API in Summer and builds the Axum router.
async fn mount(app: App, routes: Router) -> std::result::Result<Router, Box<dyn Error>> {
    let mut builder = summer::App::new();
    builder.add_component(app.store.db.clone());
    if let Some(connection) = &app.store.redis {
        builder.add_component(connection.clone());
    }
    let runtime = builder
        .use_config_str("[logger]\nformat = \"json\"\ntime_style = \"system\"")
        .add_component(app)
        .add_router(routes)
        .add_plugin(summer_web::WebPlugin)
        .build()
        .await?;
    Ok(summer_web::finalize_router(&runtime, ""))
}
// verus-boundary bce7bf273739eb33e5521baada3d0fed16ecc3b486f99f1d3b21d3641276a8ff Signals upgraded sockets at shutdown and passes the original Tokio deadline to drain after Axum finishes.
async fn serve(
    listener: tokio::net::TcpListener,
    routes: Router,
    app: &App,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let streams = app.stream_shutdown.clone();
    let (stop, deadline) = tokio::sync::oneshot::channel();
    let result = axum::serve(listener, routes)
        .with_graceful_shutdown(async move {
            shutdown.await;
            let until = tokio::time::Instant::now() + Duration::from_secs(3);
            streams.send_replace(true);
            let _ = stop.send(until);
        })
        .await;
    // Only now can no accepted HTTP request register another upgrade.
    if let Ok(until) = deadline.await {
        presence::drain(&app.stream_shutdown, until).await;
    }
    result
}

#[tokio::main]
// verus-boundary 9146756046b1bec2a030bf860264bb698c8b8858fe3ce93bee5a9c83d5ffb2af Passes the process environment and IPv4 wildcard address to the Tokio host and returns its exit result.
async fn main() -> std::result::Result<(), Box<dyn Error>> {
    run(env::vars().collect(), std::net::Ipv4Addr::UNSPECIFIED).await
}

// verus-boundary eec7777f5dc0475a5bacc7b4e622932879ddfd67c5336f52060d07606b23cb1e Loads deployment configuration, binds the listener before creating the application and supplies Summer's shutdown signal.
async fn run(
    env: Settings,
    address: std::net::Ipv4Addr,
) -> std::result::Result<(), Box<dyn Error>> {
    let config = std::fs::read_to_string(
        env.get("APP_CONFIG_PATH")
            .map(String::as_str)
            .unwrap_or("../app.config.json"),
    )?;
    let port = env.get("PORT").map_or(Ok(3001), |p| p.parse::<u16>())?;
    let listener = tokio::net::TcpListener::bind((address, port)).await?;
    let app = Application::new(serde_json::from_str(&config)?, &env).await?;
    host(listener, &app, summer::signal::shutdown_signal("api")).await
}

// verus-boundary 293cbcc244f82e02b7bbd51dd89a323ae5429d0c004503d36799cfee9a92539c Mounts and serves the Axum router, then stops and joins the Kameo Presence actor before propagating errors.
async fn host(
    listener: tokio::net::TcpListener,
    app: &App,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> std::result::Result<(), Box<dyn Error>> {
    let served = async {
        let addr = listener.local_addr()?;
        let routes = router(app.clone()).await?;
        println!("Chrono API listening on {addr}");
        serve(listener, routes, app, shutdown).await?;
        Ok::<_, Box<dyn Error>>(())
    }
    .await;
    let stopped = app.presence.stop_gracefully().await;
    app.presence.wait_for_shutdown().await;
    served?;
    stopped.map_err(|_| "failed to stop Presence")?;
    Ok(())
}

#[cfg(test)]
mod host_tests {
    use super::*;
    use std::{
        io::ErrorKind,
        process::{ExitCode, Termination},
    };
    use tokio::net::{TcpListener, TcpStream};

    #[tokio::test]
    async fn occupied_port_returns_failure_to_main() {
        let occupied = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = occupied.local_addr().unwrap().port();
        let env = Settings::from([("PORT".into(), port.to_string())]);
        let result = tokio::time::timeout(
            Duration::from_secs(3),
            run(env, std::net::Ipv4Addr::LOCALHOST),
        )
        .await
        .unwrap();
        let err = result
            .as_ref()
            .unwrap_err()
            .downcast_ref::<std::io::Error>()
            .unwrap();
        assert_eq!(err.kind(), ErrorKind::AddrInUse);
        assert_eq!(result.report(), ExitCode::FAILURE);
    }

    #[tokio::test]
    async fn shutdown_closes_http_and_joins_presence() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let config = json!({
            "name": "Studio", "permissionNamespace":"fixture", "layout":"focus", "theme":"nyx"
        });
        let app = Application::new(config, &Settings::new()).await.unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let server = host(listener, &app, async { stopped.await.unwrap() });
        let client = async {
            let response = reqwest::Client::builder()
                .no_proxy()
                .build()
                .unwrap()
                .get(format!("http://{addr}/api/healthz"))
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert!(app.presence.is_alive());
            stop.send(()).unwrap();
        };
        let (served, ()) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::join!(server, client)
        })
        .await
        .unwrap();
        served.unwrap();
        assert!(*app.stream_shutdown.borrow());
        assert!(!app.presence.is_alive());
        assert_eq!(
            TcpStream::connect(addr).await.unwrap_err().kind(),
            ErrorKind::ConnectionRefused
        );
    }
}
