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
    organization_id: Option<String>,
    actions: &'static [&'static permissions::Action],
    policy_cache: permissions::PolicyCache,
    presence: kameo::actor::ActorRef<presence::Presence>,
    http: reqwest::Client,
}
impl Application {
    // verus-boundary 3726adc31b30ea739d88fe765d907f2307d4c456bb9ed7c6e48c61ed50e17d06 Reads environment and typed URLs, applies public_service to the configured issuer and organization_config to the origin and organization ID, and constructs the authenticated HTTP client, stores and actors.
    async fn new(config: Value, env: &Settings) -> std::result::Result<App, Box<dyn Error>> {
        let mut config = catalog::AppConfig::parse(config, env)?;
        let agent_service = catalog::AgentService::from_settings(env)?;
        // The account links and bundled widget use the hosted NyxID console.
        config.agent_service = runtime_policy::public_service(
            env.get("NYXID_JWT_ISSUER")
                .map(|issuer| issuer == "https://nyx-api.chrono-ai.fun"),
            agent_service.as_ref(),
        )
        .cloned();
        let spec = catalog::document(&config);
        let http = reqwest::Client::builder()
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
        let store = store::Store::new(env).await?;
        let identity = identity::Verifier::new(env, &store, agent_service.as_ref())?;
        Ok(Arc::new(Self {
            config,
            spec,
            http,
            browser,
            org_base,
            organization_id,
            actions: permissions::ACTIONS,
            policy_cache: Default::default(),
            presence: presence::Presence::start(),
            identity,
            store,
        }))
    }
}
// verus-boundary 46fcdc2546a5c3fe5ffc6f645f698ae0bc7027639096b00353ad0c86efd78880 Reads the matched Axum path, bounded method label, HTTP status and elapsed time; record_latency selects completed requests for the tracing sink.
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
    let response = next.run(request).await;
    let status = response.status();
    if runtime_policy::record_latency(route == "/api/healthz", status.as_u16()) {
        summer::tracing::info!(
            event = "http_request",
            method,
            route,
            status = status.as_u16(),
            duration_ms = start.elapsed().as_secs_f64() * 1000.0
        );
    }
    response
}

// verus-boundary 40849afb59dc17c390ed38c0d4ec8e922c8894cc184fabf195a33f60c27fc663 Registers Axum routes, middleware and fixed response headers before handing the application to Summer.
async fn router(app: App) -> std::result::Result<Router, Box<dyn Error>> {
    let routes = catalog::routes()
        .route("/api/auth/nyxid/login", get(auth::login))
        .route(auth::AUTHORIZE_PATH, get(auth::authorize))
        .route("/api/auth/nyxid/callback", get(auth::callback))
        .route("/api/auth/nyxid/session", get(auth::session))
        .route("/api/auth/nyxid/logout", post(auth::logout))
        .route("/api/auth/nyxid/service", post(auth::service_setup::start))
        .route("/api/v1/live/connections", get(presence::upgrade))
        .merge(discussions::routes())
        .merge(permissions::routes())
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
    let runtime = summer::App::new()
        .use_config_str("[logger]\nformat = \"json\"\ntime_style = \"system\"")
        .add_component(app)
        .add_router(routes)
        .add_plugin(summer_web::WebPlugin)
        .build()
        .await?;
    Ok(summer_web::finalize_router(&runtime, ""))
}
#[tokio::main]
// verus-boundary 07457f1783a9ec81beed0b5acfcb71c34120bc7260686763568dd07e8b6137c3 Loads the JSON deployment config, binds a Tokio TCP listener and serves the assembled Axum router.
async fn main() -> std::result::Result<(), Box<dyn Error>> {
    let env = env::vars().collect::<Settings>();
    let config = std::fs::read_to_string(
        env.get("APP_CONFIG_PATH")
            .map(String::as_str)
            .unwrap_or("../app.config.json"),
    )?;
    let app = Application::new(serde_json::from_str(&config)?, &env).await?;
    let router = router(app).await?;
    let port = env.get("PORT").map_or(Ok(3001), |p| p.parse::<u16>())?;
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    println!("Chrono API listening on {}", listener.local_addr()?);
    axum::serve(listener, router).await?;
    Ok(())
}
