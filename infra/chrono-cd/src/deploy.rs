use crate::policy;
use crate::release::{deployment_target, manifest_digests, service_update, Target};
use crate::rollout_policy as rollout;
use anyhow::{anyhow, bail, ensure, Context, Result};
use reqwest::blocking::{Client, Request};
use reqwest::header::{ACCEPT, CONTENT_TYPE, IF_MATCH};
use reqwest::{Method, Url};
use serde_json::{json, Map, Value};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::time::Duration;

const PROXY: &str = "https://api.nyxid.ai/api/v1/proxy/s/chrono-cd/";
/// All operations that talk to the cluster, registry, or clock.
pub trait DeployIo {
    fn send(&mut self, request: Request) -> Result<(u16, Vec<u8>)>;
    fn wait(&mut self, duration: Duration);
    fn report(&mut self, message: &str);
}
struct Live(Client);

impl DeployIo for Live {
    // verus-boundary c1c0b9d4d29549ded29b9edb471903a449c1e4455d89c7ef487edceed8dc33e5 Executes the chrono-cd request via reqwest and returns the HTTP status and response bytes.
    fn send(&mut self, request: Request) -> Result<(u16, Vec<u8>)> {
        let response = self.0.execute(request)?;
        Ok((response.status().as_u16(), response.bytes()?.to_vec()))
    }
    // verus-boundary 01749854e6ab3cf89ea110a75cfb813e05eefaf59f241929f55d634f934ddff4 Waits for the deployment startup window on the system clock.
    fn wait(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
    // verus-boundary 26537f59ff62d8e97a07db8b76478c4cbea715f9b9b1231e27bce410a95deab5 Writes the rollout observation to the process log.
    fn report(&mut self, message: &str) {
        println!("{message}");
    }
}

// verus-boundary af89e673871d411726c93d4c8bc6b9707cc05d4da7212ad7a1e43b2f1d506665 Decodes a JSON integer for the policy predicates, with a negative sentinel for invalid input.
fn integer(value: &Value) -> i64 {
    value.as_i64().unwrap_or(-1)
}

// verus-boundary dd12f02f5ce10e6610d20e926f2d6818479a141991e79eb1101b7d6ab13fa0f0 Reads the app view and supplies the observed names, owner and generation to policy::identity.
pub fn app_identity(view: &Value, target: &Target) -> bool {
    let owner = view["owner"].as_str();
    let organization = !target.org.is_empty();
    policy::identity(
        view["name"] == target.app,
        view["project"] == target.project,
        view["owner_type"] == if organization { "org" } else { "person" },
        owner.is_some_and(|v| !v.is_empty()),
        organization,
        owner == Some(&target.org),
        integer(&view["generation"]),
    )
}

// verus-boundary 8872001dd4658379df1563c12534430783bf86a5c72f504f7094389cb995e435 Converts the result of app_identity to a deployment error.
fn check_identity(view: &Value, target: &Target) -> Result<()> {
    ensure!(
        app_identity(view, target),
        "chrono-cd returned an unexpected app identity or generation"
    );
    Ok(())
}

// verus-boundary bf70983409c89795e1ff4d1767b679ee041a6f2f6153f2b6110476b750241877 Extracts the image package component from the registry reference.
fn package(image: &str) -> &str {
    image.split([':', '@']).next().unwrap_or("")
}

// verus-boundary ea4725198a7ffeaa882eb783e2c5d6d13b152ccc199e738b9848f7334f2cdc6f Decodes the chrono-cd response as a JSON object.
fn object(value: &Value) -> Result<&Map<String, Value>> {
    value
        .as_object()
        .context("expected a chrono-cd JSON object")
}

// verus-boundary e351d1ed43c33297243353c01a8b27555d21589dd2bc6dac82d05a95b3564a20 Serializes the two managed service updates into the existing app spec and strips read-only image observations.
pub fn update_spec(current: &Value, services: &Value) -> Result<Value> {
    let mut spec = current["spec"].clone();
    let live_services = spec["services"]
        .as_object_mut()
        .context("missing live service specifications")?;
    for (name, desired) in object(services)? {
        let live = live_services
            .get_mut(name)
            .with_context(|| format!("missing live service {name}"))?;
        let image = desired["image"].as_str().context("missing desired image")?;
        ensure!(
            live["image"].as_str().map(package) == Some(package(image)),
            "Cannot deploy {name} because its image belongs to a different repository"
        );
        live["image"] = desired["image"].clone();
        if let Some(binding) = desired.get("env") {
            if live["env"].is_null() {
                live["env"] = json!({});
            }
            live["env"]
                .as_object_mut()
                .context("invalid live environment")?
                .extend(object(binding)?.clone());
        }
    }
    for live in live_services.values_mut() {
        live.as_object_mut()
            .context("invalid service specification")?
            .remove("image_digest");
    }
    Ok(spec)
}

// verus-boundary a59ac2310f0975b1730479ccc64c7fde0d99499580808df793dd3cbe2df0e75e Decodes chrono-cd service, controller and pod fields for engine_matches, autoscaler_target, capacity, pending and service_replicas.
fn verify_status(status: &Value, desired: &Value, spec: &Value, generation: i64) -> Result<()> {
    let pending = |reason: String| {
        anyhow!("部署待确认，{reason}。收到完成信号后使用原工件和 CD_VERIFY_GENERATION={generation} 只读恢复")
    };
    if status["phase"] == "progressing" {
        return Err(pending(format!(
            "集群状态 progressing，route.serving={}",
            status["route"]["serving"]
        )));
    }
    ensure!(
        policy::route_serving(
            status["phase"] == "ready",
            status["route"]["serving"] == true
        ),
        "部署尚未验证，集群状态 {}，route.serving={}",
        status["phase"].as_str().unwrap_or("unknown"),
        status["route"]["serving"]
    );
    for (name, target) in object(desired)? {
        let live = &status["services"][name];
        let configured = &spec["services"][name];
        let replicas = integer(&live["replicas"]);
        let scale = &configured["autoscaling"];
        let fixed = scale.is_null();
        let count = if fixed {
            configured.get("replicas").map_or(1, integer)
        } else {
            let controller = &live["autoscaler"];
            let desired = integer(&controller["desired_replicas"]);
            let metric = &scale["metric"];
            if !rollout::autoscaler_target(
                controller["found"] == true,
                rollout::engine_matches(
                    metric.is_null() && scale["cpu_utilization"].is_u64(),
                    controller.get("engine").is_none(),
                    metric.is_object(),
                    controller["engine"] == "keda",
                ),
                controller["min_replicas"] == scale["min_replicas"]
                    && controller["max_replicas"] == scale["max_replicas"],
                integer(&scale["min_replicas"]),
                desired,
                integer(&scale["max_replicas"]),
            ) {
                return Err(pending(format!(
                    "{name} unconfirmed autoscaler: check found, engine, min_replicas, max_replicas and desired_replicas"
                )));
            }
            desired
        };
        let pods = live["pods"].as_array().context("missing pod inventory")?;
        let digest = target["image"]
            .as_str()
            .and_then(|image| image.split_once('@'))
            .context("invalid image")?
            .1;
        let ready: Vec<_> = pods.iter().filter(|pod| pod["ready"] == true).collect();
        let capacity = rollout::capacity(fixed, count, replicas);
        if !capacity
            || rollout::pending(
                replicas,
                name.ends_with("-api"),
                ready.len() as i64,
                pods.len() as i64,
            )
        {
            return Err(pending(if !capacity {
                format!("{name} replicas: expected {count}, observed {replicas}")
            } else {
                format!("{name} still has a retiring or unready API pod")
            }));
        }
        let digests = ready.iter().all(|pod| {
            let image = pod["app_container"]["image_id"].as_str().unwrap_or("");
            policy::pod_digest(
                image == digest,
                image.ends_with(&format!("@{digest}")),
                image.ends_with(&format!("://{digest}")),
            )
        });
        ensure!(
            policy::service_replicas(
                live["phase"] == "ready",
                replicas,
                integer(&live["ready"]) >= replicas,
                integer(&live["updated"]) >= replicas,
                ready.len() as i64,
                digests
            ),
            "{name} has unverified pods"
        );
    }
    Ok(())
}
struct Session<'a> {
    key: &'a str,
    io: &'a mut dyn DeployIo,
}

impl Session<'_> {
    // verus-boundary 013cc7d60c9a23e4e4c9fd6ec5369919095e0bcb49437bead836f7aea8a91504 Sends the generation-bound HTTP request and handles the explicit missing-app decision via policy::missing and diagnostics via create_hint.
    fn call(
        &mut self,
        path: &str,
        write: Option<(&Value, i64)>,
        allow_missing: bool,
    ) -> Result<Option<Value>> {
        let method = if write.is_some() {
            Method::PUT
        } else {
            Method::GET
        };
        let mut req = Request::new(method.clone(), Url::parse(&format!("{PROXY}{path}"))?);
        req.headers_mut()
            .insert(ACCEPT, "application/json".parse()?);
        req.headers_mut().insert("X-API-Key", self.key.parse()?);
        *req.timeout_mut() = Some(Duration::from_secs(60));
        if let Some((body, generation)) = write {
            req.headers_mut()
                .insert(CONTENT_TYPE, "application/json".parse()?);
            req.headers_mut()
                .insert(IF_MATCH, generation.to_string().parse()?);
            *req.body_mut() = Some(serde_json::to_vec(body)?.into());
        }
        let (status, bytes) = self.io.send(req)?;
        if !(200..300).contains(&status) {
            let payload = serde_json::from_slice::<Value>(&bytes).unwrap_or_default();
            let code = payload["error"].as_str().unwrap_or("");
            if policy::missing(allow_missing, status.into(), code == "app_not_found") {
                return Ok(None);
            }
            let code =
                if code.len() <= 64 && code.bytes().all(|c| c.is_ascii_lowercase() || c == b'_') {
                    code
                } else {
                    ""
                };
            let hint = match policy::create_hint(
                matches!(write, Some((_, 0))),
                status,
                code == "quota_exceeded",
            ) {
                policy::CreateHint::CheckGrant => {
                    " Check the create spec, redis.enabled and platform support before retrying."
                }
                policy::CreateHint::CheckQuota => {
                    " Check account quotas including Redis max_instances before retrying."
                }
                policy::CreateHint::Other => "",
            };
            bail!("chrono-cd {method} {path} HTTP {status} {code}{hint}");
        }
        Ok(Some(
            serde_json::from_slice(&bytes).context("invalid chrono-cd response")?,
        ))
    }
}
// verus-boundary d479fdd115fbccf14a061609d1f439fc544b70ac873e70505146ee03e2f25a92 Orchestrates the chrono-cd requests, startup wait and final readback using the identity, generation, image, write and capacity predicates.
pub fn deploy(
    target: &Target,
    key: &str,
    verify_generation: Option<&str>,
    manifest: &Value,
    io: &mut dyn DeployIo,
) -> Result<Value> {
    let digests = manifest_digests(target, manifest)?;
    let mut services = json!({});
    for kind in object(&digests)?.keys() {
        let name = format!("{}-{kind}", target.prefix);
        let image = manifest["services"][&name]["image"]
            .as_str()
            .context("missing manifest image")?;
        services[&name] = service_update(target, kind, image);
    }
    ensure!(!key.is_empty(), "Missing CHRONO_CD_API_KEY");
    let expected = verify_generation
        .map(|text| {
            let n = text
                .parse::<i64>()
                .ok()
                .filter(|n| rollout::recovery_generation(*n, n.to_string() == text));
            n.context("CD_VERIFY_GENERATION must be a positive decimal safe integer")
        })
        .transpose()?;
    let mut session = Session { key, io };
    let current = session.call(&target.app_path, None, expected.is_none())?;
    let mut spec = manifest.clone();
    let mut matches = Vec::new();
    if let Some(view) = &current {
        check_identity(view, target)?;
        let generation = integer(&view["generation"]);
        ensure!(
            expected.is_none_or(|n| n == generation),
            "generation superseded"
        );
        spec = update_spec(view, &services)?;
        for (name, service) in object(&services)? {
            let live = &view["spec"]["services"][name];
            matches.push(rollout::service_matches(
                live["image"] == service["image"],
                service.get("env").is_some(),
                live["env"]["NYXID_ORG_ID"] == service["env"]["NYXID_ORG_ID"],
            ));
        }
    }
    let write = policy::apply(
        current.is_some(),
        matches.first().copied().unwrap_or(false),
        matches.get(1).copied().unwrap_or(false),
    );
    let applied = if write {
        ensure!(
            expected.is_none(),
            "original manifest differs from the requested generation"
        );
        let previous = current.as_ref().map_or(0, |v| integer(&v["generation"]));
        let applied = session
            .call(&target.app_path, Some((&spec, previous)), false)?
            .context("missing PUT response")?;
        check_identity(&applied, target)?;
        ensure!(
            policy::next_generation(previous, integer(&applied["generation"])),
            "unexpected generation"
        );
        session.io.report(&format!(
            "已接收 generation {}，只读恢复用 CD_VERIFY_GENERATION={}",
            applied["generation"], applied["generation"]
        ));
        session.io.wait(Duration::from_secs(480));
        applied
    } else {
        current.context("missing app")?
    };
    let status = session
        .call(&target.status_path, None, false)?
        .context("missing status")?;
    verify_status(&status, &services, &spec, integer(&applied["generation"]))?;
    let actual = session
        .call(&target.app_path, None, false)?
        .context("missing app")?;
    check_identity(&actual, target)?;
    ensure!(
        policy::same_rollout(
            integer(&applied["generation"]),
            integer(&actual["generation"]),
            actual["owner"] == applied["owner"]
        ),
        "rollout was replaced"
    );
    for (name, service) in object(&services)? {
        let live = &actual["spec"]["services"][name];
        ensure!(
            policy::redis_available(
                spec["services"][name]["addon_env"]["redis"].is_object(),
                actual["addons"]["redis"]["state"] == "ready",
            ),
            "Check addons.redis.state and wait for ready, then verify with CD_VERIFY_GENERATION={}",
            actual["generation"]
        );
        let digest = service["image"]
            .as_str()
            .and_then(|image| image.split_once('@'))
            .context("invalid image")?
            .1;
        ensure!(
            rollout::service_matches(
                true,
                service.get("env").is_some(),
                live["env"]["NYXID_ORG_ID"] == service["env"]["NYXID_ORG_ID"]
            ),
            "{name} NYXID_ORG_ID differs from deployment organization"
        );
        ensure!(
            policy::live_image(
                live["image"] == service["image"],
                live["image_digest"] == digest
            ),
            "{name} live image reference or digest differs from this build"
        );
    }
    let url = Url::parse(actual["url"].as_str().context("missing app URL")?)?;
    ensure!(
        url.scheme() == "https",
        "chrono-cd returned an invalid app URL"
    );
    Ok(
        json!({"project":actual["project"],"app":actual["name"],"generation":actual["generation"],
        "revision":actual["revision"],"url":url.origin().ascii_serialization(),"status":status["phase"]}),
    )
}

// verus-boundary 116de5a59ca5e63b88fde6b56af65612b28d33d34002e0bc1830256e8f07888f Reads the CLI manifest and environment, invokes deploy and writes Actions outputs and the summary.
pub fn run(args: &[String]) -> Result<()> {
    let [manifest] = args else {
        bail!("usage: chrono-app-infra deploy app.json");
    };
    let target = deployment_target(
        &env::var("GITHUB_REPOSITORY")?,
        &env::var("CD_PROJECT")?,
        &env::var("CD_APP")?,
        &env::var("CD_ORG").unwrap_or_default(),
    )?;
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let manifest = serde_json::from_slice(&fs::read(manifest)?)?;
    let result = deploy(
        &target,
        &env::var("CHRONO_CD_API_KEY").context("Missing CHRONO_CD_API_KEY")?,
        env::var("CD_VERIFY_GENERATION").ok().as_deref(),
        &manifest,
        &mut Live(client),
    )?;
    println!("{}", serde_json::to_string(&result)?);
    let url = result["url"].as_str().context("missing deployment URL")?;
    if let Some(path) = env::var_os("GITHUB_OUTPUT") {
        writeln!(
            OpenOptions::new().append(true).create(true).open(path)?,
            "url={url}"
        )?;
    }
    if let Some(path) = env::var_os("GITHUB_STEP_SUMMARY") {
        writeln!(
            OpenOptions::new().append(true).create(true).open(path)?,
            "\n## Deployment complete\n\n[{}]({url}) · generation {} · revision {}",
            target.app,
            result["generation"],
            result["revision"]
        )?;
    }
    Ok(())
}
