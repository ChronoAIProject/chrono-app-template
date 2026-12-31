use super::*;
use serde::{Deserialize, Serialize};
use summer_web::extractor::Component;
use utoipa::{OpenApi, ToSchema};

#[derive(Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
enum Layout {
    Workspace,
    Gallery,
    Focus,
    Corporate,
    Observatory,
}
#[derive(Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
enum Theme {
    Nyx,
    Cma,
    Chronoai,
    Holo,
    Matrix,
    Light,
}
/// The trusted service identity published to hosted NyxID users.
#[derive(Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentService {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_slug: Option<String>,
}
impl AgentService {
    // verus-boundary 78ba845879e3b58e800c552426278caab34e4ac882bde1b7193526f3342cb01b Reads NyxID environment values, converts strings for valid_identifier and identity::ident, and constructs the service binding selected by config_policy::service.
    pub fn from_settings(env: &Settings) -> std::result::Result<Option<Self>, Box<dyn Error>> {
        let primary = env.get("NYXID_SERVICE_ID");
        let slug = env.get("NYXID_CATALOG_SLUG");
        let catalog_id = env.get("NYXID_CATALOG_SERVICE_ID");
        let valid_slug =
            slug.is_some_and(|slug| config_policy::valid_identifier(slug.as_bytes(), false));
        use config_policy::Service;
        match config_policy::service(
            primary.is_some(),
            slug.is_some(),
            catalog_id.is_some(),
            valid_slug,
            catalog_id.is_some_and(|id| identity::ident(id)),
        ) {
            Service::Direct => Ok(primary.map(|id| Self {
                id: id.clone(),
                catalog_slug: None,
            })),
            Service::Catalog => Ok(Some(Self {
                id: catalog_id.expect("complete catalog binding").clone(),
                catalog_slug: slug.cloned(),
            })),
            Service::Incomplete => {
                Err("configure both NyxID catalog settings and proxy identity".into())
            }
            Service::Invalid => Err("invalid NyxID catalog slug or service ID".into()),
        }
    }
}
/// Optional workspace surfaces. No module is active on a fresh deployment.
#[derive(Clone, Default, Deserialize, Serialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Modules {
    pub notifications: bool,
    pub connections: bool,
    pub activity: bool,
    pub tasks: bool,
    pub approvals: bool,
    pub costs: bool,
    pub analytics: bool,
}

#[derive(Clone, Deserialize, Serialize, ToSchema)]
pub struct AppConfig {
    #[schema(min_length = 1, max_length = 80)]
    name: String,
    #[serde(rename = "permissionNamespace")]
    pub permission_namespace: String,
    #[schema(inline)]
    layout: Layout,
    #[schema(inline)]
    theme: Theme,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modules: Option<Modules>,
    #[serde(default)]
    assistant: bool,
    #[serde(
        rename = "agentService",
        skip_deserializing,
        skip_serializing_if = "Option::is_none"
    )]
    pub agent_service: Option<AgentService>,
}
impl AppConfig {
    // verus-boundary 0cb2fc51ec443e5d779bcbc7537f955e7e1f2fbca500e30402d9e0912a01d4d9 Maps the optional deployment flag to the verified task_module decision shared by routes, grants and API discovery.
    pub fn tasks_enabled(&self) -> bool {
        config_policy::task_module(self.modules.as_ref().map(|m| m.tasks))
    }

    // verus-boundary c87c65b220976db21048f9e568713a92a0c23aee61bef45c1807e91093e8fcac Deserializes the deployment JSON, counts and trims Unicode scalars, and parses the environment flag before applying verified name, valid_identifier and assistant decisions.
    pub fn parse(value: Value, env: &Settings) -> std::result::Result<Self, Box<dyn Error>> {
        let mut config: Self = serde_json::from_value(value)?;
        if !config_policy::name(
            config.name.trim().chars().count(),
            config.name.chars().any(char::is_control),
        ) {
            return Err("invalid app.config.json name".into());
        }
        config.name = config.name.trim().into();
        let namespace = config.permission_namespace.as_bytes();
        if !config_policy::valid_identifier(namespace, true) {
            return Err("invalid app.config.json permissionNamespace".into());
        }
        let enabled = env
            .get("NYX_ASSISTANT_ENABLED")
            .map(|v| v.parse())
            .transpose()?;
        config.assistant = config_policy::assistant(enabled);
        Ok(config)
    }
}
#[derive(Serialize, ToSchema)]
struct Health {
    status: &'static str,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Identity {
    subject: String,
    service_id: String,
}
#[utoipa::path(get,path="/api/healthz",responses((status=200,description="Service is ready",body=Health)))]
// verus-boundary 8257207202d623f08ff1cd9edc04ee6f7703da56d00b7bdb63444445ab4b13c9 Encodes the HTTP readiness response.
async fn health() -> Json<Health> {
    Json(Health { status: "ok" })
}
/// Read the app name and default appearance
#[utoipa::path(get,path="/api/app",operation_id="getAppConfig",responses((status=200,description="Published application defaults",body=AppConfig)))]
// verus-boundary cb729878c48ad689c255b59d3abb713403ee110c74b5871bdc80f2f03c48ef08 Obtains the Summer App component and serializes its configured settings as an Axum JSON response.
async fn app_config(Component(a): Component<App>) -> Json<AppConfig> {
    Json(a.config.clone())
}
/// Read the caller's verified NyxID identity
#[utoipa::path(get,path="/api/v1/me",operation_id="getMyIdentity",security(("NyxIDProxy"=[])),responses((status=200,description="Verified caller",body=Identity),(status=401,description="Invalid assertion"),(status=503,description="Identity service unavailable")))]
// verus-boundary 15fd4fbe1b871455784c5fe4df1fbf91f6c403d7e524a77e98e768fe4cf760c7 Obtains verified identity claims through the HTTP identity client and serializes the subject and service ID.
async fn me(State(a): State<App>, h: HeaderMap) -> Result<Json<Identity>> {
    let (_, _, c) = a.identity.verify(&a, &h).await?;
    Ok(Json(Identity {
        subject: c.subject,
        service_id: c.service,
    }))
}
#[derive(OpenApi)]
#[openapi(paths(health,app_config,me, permissions::read, permissions::update, permissions::options, permissions::read_service_account_grant, permissions::update_service_account_grant),components(schemas(Health,AppConfig,Identity,permissions::OrganizationPermissions,permissions::ActionPermissions,permissions::Edit,permissions::ClaimOptions,permissions::ServiceAccountGrant,permissions::ServiceAccountGrantUpdate)),servers((url="/")))]
struct Catalog;
// verus-boundary 0af22469e5b8c750fa52b97201a3b796bf4c7ad57b9697e3555ea991a738d7fa Merges the generated utoipa schema, optional task_module operations and embedded discussion JSON into an OpenAPI document and installs the delegation header schema.
pub fn document(config: &AppConfig) -> Value {
    let mut spec = serde_json::to_value(Catalog::openapi()).unwrap();
    spec["info"] = json!({"title":config.name,"version":"1.0.0"});
    let mut discussions: Value =
        serde_json::from_str(include_str!("discussion-openapi.json")).expect("discussion catalog");
    for path in ["/paths", "/components/schemas"] {
        spec.pointer_mut(path)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .append(
                discussions
                    .pointer_mut(path)
                    .unwrap()
                    .as_object_mut()
                    .unwrap(),
            );
    }
    if config.tasks_enabled() {
        let mut tasks: Value =
            serde_json::from_str(include_str!("task-openapi.json")).expect("task catalog");
        for path in ["/paths", "/components/schemas"] {
            spec.pointer_mut(path)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .append(tasks.pointer_mut(path).unwrap().as_object_mut().unwrap());
        }
    }
    for k in ["securitySchemes", "responses"] {
        spec["components"][k] = discussions["components"][k].take();
    }
    spec["components"]["securitySchemes"]["NyxIDGrantDelegation"] = json!({
        "type": "apiKey", "in": "header", "name": "X-NyxID-Delegation-Token",
        "description": "A short-lived account:read token injected by the designated NyxID service connection."
    });
    spec
}

// OpenAPI security alternatives are OR-ed. Schemes within an alternative are AND-ed.
// verus-boundary b212e5f5ce93ac3d32d51ebadf1e5a6e5fc31dc9785677a0b68112b329c26b63 Decodes an OpenAPI security alternative and passes its scheme count and proxy scopes to nyxid_security_alternative.
fn nyxid_security(requirement: &Value) -> bool {
    requirement.as_object().is_some_and(|schemes| {
        config_policy::nyxid_security_alternative(
            schemes.len(),
            schemes
                .get("NyxIDProxy")
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty),
        )
    })
}

// verus-boundary 62fa7f4b16bc765f16f85850c26ab4729d9c395498094d008b6c6bd2ea8a9377 Reads inherited and operation-level security from OpenAPI JSON, filters alternatives via nyxid_security and discoverable_operation, then writes the selected operations back into the document.
fn nyxid_document(mut spec: Value) -> Value {
    let default_security = spec.get("security").cloned();
    // Each published operation below carries its effective security, including inherited rules.
    spec.as_object_mut().unwrap().remove("security");
    spec["paths"].as_object_mut().unwrap().retain(|_, item| {
        let mut has_operation = false;
        item.as_object_mut().unwrap().retain(|method, operation| {
            if !matches!(
                method.as_str(),
                "get" | "put" | "post" | "delete" | "options" | "head" | "patch" | "trace"
            ) {
                return true;
            }
            if let Some(security) = operation.get("security").or(default_security.as_ref()) {
                let Some(alternatives) = security.as_array() else {
                    return false;
                };
                let allowed: Vec<_> = alternatives
                    .iter()
                    .filter(|rule| nyxid_security(rule))
                    .cloned()
                    .collect();
                if !config_policy::discoverable_operation(alternatives.len(), allowed.len()) {
                    return false;
                }
                operation["security"] = Value::Array(allowed);
            }
            has_operation = true;
            true
        });
        has_operation
    });
    spec
}

// verus-boundary c0695d109c80640c5fd103c375ba2aad5b93528adade0743680a03aaf07d4cb2 Registers the public and NyxID OpenAPI document and API handlers on the Axum router.
pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/healthz", get(health))
        .route("/api/app", get(app_config))
        .route("/api/v1/me", get(me))
        .route(
            "/api/openapi.json",
            get(|State(a): State<App>| async move { Json(a.spec.clone()) }),
        )
        .route(
            "/api/nyxid/openapi.json",
            get(|State(a): State<App>| async move { Json(nyxid_document(a.spec.clone())) }),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_respects_inherited_security_and_operation_overrides() {
        let spec = json!({
            "security": [{"BrowserSession": []}],
            "paths": { "/entries": {
                "get": {},
                "post": {"security": [{"NyxIDProxy": []}]},
                "put": {"security": [{"NyxIDProxy": [], "BrowserSession": []}]},
                "head": {"security": []}
            }}
        });
        let catalog = nyxid_document(spec);
        assert_eq!(
            catalog["paths"]["/entries"],
            json!({
                "post": {"security": [{"NyxIDProxy": []}]},
                "head": {"security": []}
            })
        );
    }
}
