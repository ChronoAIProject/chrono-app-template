mod access_policy;
mod auth;
mod catalog;
mod config_policy;
mod discussions;
mod identity;
mod permissions;
mod replay;
mod store;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use std::{collections::HashMap, env, error::Error, sync::Arc, time::Duration};

type Settings = HashMap<String, String>;
type App = Arc<Application>;
type Result<T> = std::result::Result<T, ApiError>;
#[derive(Debug, Clone, Copy)]
struct ApiError(StatusCode, &'static str);
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error":self.1}))).into_response()
    }
}
impl From<mongodb::error::Error> for ApiError {
    fn from(_: mongodb::error::Error) -> Self {
        Self(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
    }
}
fn invalid(code: &'static str) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, code)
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
    agent_key_grant_service_id: Option<String>,
    proxy_grant_service_id: Option<String>,
    actions: &'static [&'static permissions::Action],
    policy_cache: permissions::PolicyCache,
    http: reqwest::Client,
}
impl Application {
    async fn new(config: Value, env: &Settings) -> std::result::Result<App, Box<dyn Error>> {
        let mut config = catalog::AppConfig::parse(config, env)?;
        let agent_service = catalog::AgentService::from_settings(env)?;
        // The account links and bundled widget use the hosted NyxID console.
        if env
            .get("NYXID_JWT_ISSUER")
            .is_some_and(|issuer| issuer == "https://nyx-api.chrono-ai.fun")
        {
            config.agent_service = agent_service.clone();
        }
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
        let org_base = identity::endpoint(&base, false)?;
        if org_base.path() != "/" {
            return Err("NYXID_BASE_URL must be an origin".into());
        }
        let organization_id = env
            .get("NYXID_ORG_ID")
            .filter(|org| !org.is_empty())
            .cloned();
        if organization_id
            .as_deref()
            .is_some_and(|org| !auth::org_id(org))
        {
            return Err("invalid NYXID_ORG_ID".into());
        }
        let agent_key_grant_service_id = env.get("NYXID_AGENT_KEY_GRANT_SERVICE_ID").cloned();
        if agent_key_grant_service_id
            .as_deref()
            .is_some_and(|service| {
                !permissions::service_account_id(service)
                    || organization_id
                        .as_deref()
                        .is_none_or(|org| !permissions::service_account_id(org))
                    || browser.is_none()
            })
        {
            return Err("NYXID_AGENT_KEY_GRANT_SERVICE_ID requires a Catalog service UUID, an organization UUID and NyxID OAuth configuration".into());
        }
        let store = store::Store::new(env).await?;
        let identity = identity::Verifier::new(env, &store.db, agent_service.as_ref())?;
        let proxy_grant_service_id = env.get("NYXID_PROXY_GRANT_SERVICE_ID").cloned();
        if proxy_grant_service_id.as_deref().is_some_and(|service| {
            !permissions::service_account_id(service)
                || !identity.trusts_service(service)
                || organization_id
                    .as_deref()
                    .is_none_or(|org| !permissions::service_account_id(org))
                || browser.is_none()
        }) {
            return Err("NYXID_PROXY_GRANT_SERVICE_ID requires an already trusted NyxID connection UUID, an organization UUID and NyxID OAuth configuration".into());
        }
        Ok(Arc::new(Self {
            config,
            spec,
            http,
            browser,
            org_base,
            organization_id,
            agent_key_grant_service_id,
            proxy_grant_service_id,
            actions: permissions::ACTIONS,
            policy_cache: Default::default(),
            identity,
            store,
        }))
    }
}
fn router(app: App) -> Router {
    catalog::routes()
        .route("/api/auth/nyxid/login", get(auth::login))
        .route("/api/auth/nyxid/callback", get(auth::callback))
        .route("/api/auth/nyxid/session", get(auth::session))
        .route("/api/auth/nyxid/logout", post(auth::logout))
        .route("/api/auth/nyxid/service", post(auth::service_setup::start))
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
        .with_state(app)
}
#[tokio::main]
async fn main() -> std::result::Result<(), Box<dyn Error>> {
    let env = env::vars().collect::<Settings>();
    let config = std::fs::read_to_string(
        env.get("APP_CONFIG_PATH")
            .map(String::as_str)
            .unwrap_or("../app.config.json"),
    )?;
    let app = Application::new(serde_json::from_str(&config)?, &env).await?;
    let port = env.get("PORT").map_or(Ok(3001), |p| p.parse::<u16>())?;
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    println!("Chrono API listening on {}", listener.local_addr()?);
    axum::serve(listener, router(app)).await?;
    Ok(())
}
