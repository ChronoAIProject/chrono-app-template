use anyhow::Result;
use chrono_app_infra::deploy::{deploy, DeployIo};
use chrono_app_infra::release::{deployment_target, image_specs, Target};
use reqwest::blocking::Request;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::time::Duration;

struct Fixture {
    target: Target,
    manifest: Value,
    app: Value,
    status: Value,
}

impl Fixture {
    fn new(org: &str) -> Self {
        let target = deployment_target("org/demo", "apps", "demo", org).unwrap();
        let digests = json!({"api":format!("sha256:{}","b".repeat(64)), "web":format!("sha256:{}","a".repeat(64))});
        let (manifest, _) = image_specs(&target, &digests).unwrap();
        let mut app = json!({"name":"demo","project":"apps","owner":if org.is_empty() {"person-id"} else {org},
            "owner_type":if org.is_empty() {"person"} else {"org"},"generation":3,"revision":2,
            "url":"https://demo.example/","spec":manifest,"addons":{"redis":{"state":"ready"}}});
        let mut status = json!({"phase":"ready","route":{"serving":true},"services":{}});
        for (kind, n) in [("web", 1), ("api", 1)] {
            let name = format!("demo-{kind}");
            let s = &mut app["spec"]["services"][&name];
            s["image_digest"] = digests[kind].clone();
            let pod = json!({"ready":true,"app_container":{"image_id":s["image"]}});
            status["services"][name] =
                json!({"phase":"ready","replicas":n,"ready":n,"updated":n,"pods":vec![pod;n]});
        }
        Self {
            target,
            manifest,
            app,
            status,
        }
    }
    fn run(&self, io: &mut Mock, generation: Option<&str>) -> Result<Value> {
        deploy(&self.target, "test-only", generation, &self.manifest, io)
    }
    fn verify(&self, status: Value, final_app: Value) -> Result<Value> {
        let mut io = Mock::new(vec![
            (200, self.app.clone()),
            (200, status),
            (200, final_app),
        ]);
        let res = self.run(&mut io, Some("3"));
        assert!(io.requests.iter().all(|req| req.method() == "GET"));
        assert!(io.waits.is_empty());
        res
    }
}

struct Mock {
    replies: VecDeque<(u16, Value)>,
    requests: Vec<Request>,
    waits: Vec<u64>,
}

impl Mock {
    fn new(replies: Vec<(u16, Value)>) -> Self {
        Self {
            replies: replies.into(),
            requests: vec![],
            waits: vec![],
        }
    }
    fn written(&self) -> Vec<(String, Value)> {
        self.requests
            .iter()
            .filter(|r| r.method() == "PUT")
            .map(|r| {
                (
                    r.headers()["if-match"].to_str().unwrap().into(),
                    serde_json::from_slice(r.body().unwrap().as_bytes().unwrap()).unwrap(),
                )
            })
            .collect()
    }
}

impl DeployIo for Mock {
    fn send(&mut self, request: Request) -> Result<(u16, Vec<u8>)> {
        assert_eq!(request.headers()["X-API-Key"], "test-only");
        assert_eq!(request.headers()["accept"], "application/json");
        assert_eq!(request.timeout(), Some(&Duration::from_secs(60)));
        assert!(request
            .url()
            .as_str()
            .starts_with("https://api.nyxid.ai/api/v1/proxy/s/chrono-cd/"));
        if request.method() == "PUT" {
            assert_eq!(request.headers()["content-type"], "application/json");
        }
        self.requests.push(request);
        let (code, json) = self.replies.pop_front().expect("unexpected request");
        Ok((code, serde_json::to_vec(&json)?))
    }
    fn wait(&mut self, duration: Duration) {
        self.waits.push(duration.as_secs());
    }
    fn report(&mut self, _message: &str) {}
}

#[test]
fn create_checks_generation_identity_route_and_reads_status_once_after_wait() {
    let mut f = Fixture::new("");
    f.app["generation"] = json!(1);
    let mut io = Mock::new(vec![
        (404, json!({"error":"app_not_found"})),
        (201, f.app.clone()),
        (200, f.status.clone()),
        (200, f.app.clone()),
    ]);
    let result = f.run(&mut io, None).unwrap();
    assert_eq!(result["url"], "https://demo.example");
    assert_eq!(result["generation"], 1);
    assert_eq!(io.written(), vec![("0".into(), f.manifest)]);
    assert_eq!(io.waits, [480]);
    let paths: Vec<_> = io
        .requests
        .iter()
        .map(|r| (r.method().as_str(), r.url().path().ends_with("/status")))
        .collect();
    assert_eq!(
        paths,
        [
            ("GET", false),
            ("PUT", false),
            ("GET", true),
            ("GET", false)
        ]
    );
}

#[test]
fn only_explicit_missing_is_created_and_uncertain_writes_are_never_replayed() {
    let f = Fixture::new("");
    for (replies, count) in [
        (vec![(404, json!({"error":"route"}))], 1),
        (vec![(403, json!({}))], 1),
        (
            vec![
                (404, json!({"error":"app_not_found"})),
                (409, json!({"error":"stale_generation"})),
            ],
            2,
        ),
        (
            vec![
                (404, json!({"error":"app_not_found"})),
                (201, f.app.clone()),
            ],
            2,
        ),
    ] {
        let mut io = Mock::new(replies);
        assert!(f.run(&mut io, None).is_err());
        assert_eq!(io.requests.len(), count);
        assert!(io.waits.is_empty());
    }
}

#[test]
fn rejects_wrong_target_manifest_live_spec_and_scope() {
    for field in ["project", "owner_type"] {
        let mut f = Fixture::new("");
        f.app[field] = json!("other");
        let mut io = Mock::new(vec![(200, f.app.clone())]);
        assert!(f.run(&mut io, None).is_err());
    }
    let mut f = Fixture::new("");
    f.app["spec"]["services"]["demo-web"]["image"] = json!("ghcr.io/other/web:v1");
    assert!(f
        .run(&mut Mock::new(vec![(200, f.app.clone())]), None)
        .is_err());
    f.manifest["services"]["demo-api"]["image"] = json!("ghcr.io/other/api:v1");
    assert!(f.run(&mut Mock::new(vec![]), None).is_err());
}

#[test]
fn verify_only_never_writes_and_requires_the_exact_generation() {
    let f = Fixture::new("");
    for bad in ["", "0", "-1", "03", "3.0", " 3", "3e0", "9007199254740992"] {
        let e = f.run(&mut Mock::new(vec![]), Some(bad)).unwrap_err();
        assert!(e.to_string().contains("CD_VERIFY_GENERATION"));
    }
    for reply in [
        (404, json!({"error":"app_not_found"})),
        (200, f.app.clone()),
    ] {
        let mut io = Mock::new(vec![reply]);
        assert!(f.run(&mut io, Some("2")).is_err());
        assert_eq!(io.requests.len(), 1);
    }
    let mut io = Mock::new(vec![
        (200, f.app.clone()),
        (200, f.status.clone()),
        (200, f.app.clone()),
    ]);
    assert_eq!(f.run(&mut io, None).unwrap()["generation"], 3);
    assert_eq!(io.requests.len(), 3);
    assert!(io.written().is_empty());
    assert!(io.waits.is_empty());
}

#[test]
fn concurrent_readonly_checks_report_each_generation_independently() {
    std::thread::scope(|threads| {
        for i in 0..32 {
            threads.spawn(move || {
                let f = Fixture::new("");
                let mut actual = f.app.clone();
                if i % 2 == 0 {
                    actual["generation"] = json!(4);
                }
                assert_eq!(f.verify(f.status.clone(), actual).is_ok(), i % 2 != 0);
            });
        }
    });
}

const ORG: &str = "90ab1301-7d51-4c03-810f-5d65291eeb03";

#[test]
fn org_identity_repairs_the_org_binding_and_preserves_existing_env() {
    let mut f = Fixture::new(ORG);
    f.app["spec"]["services"]["worker"] = json!({"image":"other:v1","image_digest":"read-only"});
    let mut before = f.app.clone();
    before["generation"] = json!(2);
    before["spec"]["services"]["demo-api"]["env"] = json!({"CUSTOM":"retained"});
    let mut io = Mock::new(vec![
        (200, before.clone()),
        (200, f.app.clone()),
        (200, f.status.clone()),
        (200, f.app.clone()),
    ]);
    f.run(&mut io, None).unwrap();
    let writes = io.written();
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].0, "2");
    assert_eq!(
        writes[0].1["services"]["demo-api"]["env"],
        json!({"CUSTOM":"retained","NYXID_ORG_ID":ORG})
    );
    assert_eq!(
        writes[0].1["services"]["worker"],
        json!({"image":"other:v1"})
    );
    assert!(io
        .requests
        .iter()
        .all(|r| r.url().query().unwrap().ends_with(ORG)));
    let retry = f.verify(f.status.clone(), f.app.clone()).unwrap();
    assert_eq!(retry["generation"], f.app["generation"]);
    let mut dropped = f.app.clone();
    dropped["spec"]["services"]["demo-api"]["env"]
        .as_object_mut()
        .unwrap()
        .remove("NYXID_ORG_ID");
    assert!(f
        .verify(f.status.clone(), dropped)
        .unwrap_err()
        .to_string()
        .contains("NYXID_ORG_ID"));
}

#[test]
fn rejects_mismatched_or_absent_pinned_images_before_status_or_writes() {
    let f = Fixture::new("");
    let mut wrong = f.app.clone();
    wrong["spec"]["services"]["demo-api"]["image"] = json!("ghcr.io/org/demo-api@sha256:changed");
    let mut io = Mock::new(vec![(200, wrong)]);
    assert!(f.run(&mut io, Some("3")).is_err());
    assert_eq!(io.requests.len(), 1);
    assert!(io.written().is_empty());
}

#[test]
fn failed_snapshot_stops_before_the_final_app_read_and_preserves_pending_generation() {
    let f = Fixture::new("");
    for kind in [
        "progressing",
        "extra",
        "draining",
        "route",
        "digest",
        "missing",
        "error",
    ] {
        let mut s = f.status.clone();
        let api = &mut s["services"]["demo-api"];
        match kind {
            "extra" => api["replicas"] = json!(2),
            "draining" => api["pods"]
                .as_array_mut()
                .unwrap()
                .push(json!({"ready":false})),
            "route" => s["route"]["serving"] = json!(false),
            "digest" => api["pods"][0]["app_container"]["image_id"] = json!("old"),
            "missing" => api["pods"] = json!([]),
            _ => s["phase"] = json!(kind),
        }
        let mut io = Mock::new(vec![(200, f.app.clone()), (200, s)]);
        let error = f.run(&mut io, None).unwrap_err().to_string();
        if ["progressing", "draining", "extra"].contains(&kind) {
            assert!(error.contains("CD_VERIFY_GENERATION=3"), "{error}");
        }
        if kind == "draining" {
            assert!(error.contains("retiring or unready API pod"), "{error}");
        }
        if kind == "error" {
            assert!(
                error.contains("error") && !error.contains("待确认"),
                "{error}"
            );
        }
        assert_eq!(io.requests.len(), 2);
        assert!(io.written().is_empty());
    }
}

#[test]
fn fixed_capacity_comes_from_live_spec_and_hpa_requires_a_controller() {
    let mut f = Fixture::new("");
    f.app["spec"]["services"]["demo-api"]["replicas"] = json!(3);
    let mut io = Mock::new(vec![(200, f.app.clone()), (200, f.status.clone())]);
    assert!(f
        .run(&mut io, None)
        .unwrap_err()
        .to_string()
        .contains("replica"));
    let api = &mut f.status["services"]["demo-api"];
    let pod = api["pods"][0].clone();
    for field in ["replicas", "ready", "updated"] {
        api[field] = json!(3);
    }
    api["pods"] = json!([pod, pod, pod]);
    f.verify(f.status.clone(), f.app.clone()).unwrap();
    let configured = &mut f.app["spec"]["services"]["demo-api"];
    configured.as_object_mut().unwrap().remove("replicas");
    configured["autoscaling"] = json!({"min_replicas":1,"max_replicas":3,"cpu_utilization":65});
    let error = f.verify(f.status.clone(), f.app.clone()).unwrap_err();
    assert!(error.to_string().contains("autoscaler"));
    f.status["services"]["demo-api"]["autoscaler"] =
        json!({"found":true,"min_replicas":1,"max_replicas":3,"desired_replicas":3});
    f.verify(f.status.clone(), f.app.clone()).unwrap();
}

#[test]
fn autoscaling_checks_the_controller_target_before_counting_ready_pods() {
    for (service, metric) in [("demo-api", false), ("demo-web", true)] {
        let mut f = Fixture::new("");
        let config = &mut f.app["spec"]["services"][service];
        config["autoscaling"] = json!({"min_replicas":2,"max_replicas":5,"cpu_utilization":60});
        let live = &mut f.status["services"][service];
        for field in ["replicas", "ready", "updated"] {
            live[field] = json!(2);
        }
        let pod = live["pods"][0].clone();
        live["pods"] = json!([pod, pod]);
        live["autoscaler"] = json!({"found":true,"min_replicas":2,"max_replicas":5,
            "current_replicas":2,"desired_replicas":2});
        if metric {
            config["autoscaling"]["metric"] = json!({"name":"queue_depth","average_per_pod":10});
            live["autoscaler"]["engine"] = json!("keda");
        }
        assert_eq!(
            f.verify(f.status.clone(), f.app.clone()).unwrap()["generation"],
            3
        );
        let mut scaling = f.status.clone();
        scaling["services"][service]["autoscaler"]["desired_replicas"] = json!(5);
        let error = f.verify(scaling, f.app.clone()).unwrap_err().to_string();
        assert!(
            error.contains("expected 5")
                && error.contains("observed 2")
                && error.contains("CD_VERIFY_GENERATION=3"),
            "{error}"
        );
        for (field, bad) in [
            ("found", json!(false)),
            ("desired_replicas", Value::Null),
            ("desired_replicas", json!(1)),
            ("desired_replicas", json!(6)),
            ("min_replicas", json!(1)),
            ("max_replicas", json!(4)),
            ("engine", if metric { json!("hpa") } else { json!("keda") }),
        ] {
            let mut status = f.status.clone();
            status["services"][service]["autoscaler"][field] = bad;
            let error = f.verify(status, f.app.clone()).unwrap_err().to_string();
            assert!(
                error.contains("autoscaler") && error.contains(service),
                "{error}"
            );
        }
        for fault in ["digest", "ready", "updated", "route", "pods"] {
            let mut status = f.status.clone();
            let live = &mut status["services"][service];
            match fault {
                "digest" => live["pods"][1]["app_container"]["image_id"] = json!("old"),
                "pods" => live["pods"][1]["ready"] = json!(false),
                "route" => status["route"]["serving"] = json!(false),
                field => live[field] = json!(1),
            }
            assert!(f.verify(status, f.app.clone()).is_err(), "{fault}");
        }
    }
}

#[test]
fn redis_grant_capacity_and_pending_are_actionable_without_replaying_creation() {
    let mut f = Fixture::new("");
    for (status, code, hint) in [
        (400, "invalid_request", "redis.enabled"),
        (501, "redis_disabled", "redis.enabled"),
        (409, "quota_exceeded", "max_instances"),
    ] {
        let mut io = Mock::new(vec![
            (404, json!({"error":"app_not_found"})),
            (status, json!({"error":code})),
        ]);
        let err = f.run(&mut io, None).unwrap_err().to_string();
        assert!(err.contains(hint) && err.contains(code), "{err}");
        assert_eq!(io.written().len(), 1);
    }
    f.app["addons"]["redis"]["state"] = json!("provisioning");
    let err = f
        .verify(f.status.clone(), f.app.clone())
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("addons.redis.state") && err.contains("CD_VERIFY_GENERATION=3"),
        "{err}"
    );
}

#[test]
fn old_mongo_app_keeps_provider_and_has_no_redis_dependency() {
    let mut f = Fixture::new("");
    f.app.as_object_mut().unwrap().remove("addons");
    let spec = &mut f.app["spec"];
    spec["addons"] = json!({"mongodb":{}});
    let service = &mut spec["services"]["demo-api"];
    service["addon_env"]
        .as_object_mut()
        .unwrap()
        .remove("redis");
    service["env"] = json!({"EVENT_STORE_PROVIDER":"mongo","CUSTOM":"unchanged"});
    let mut before = f.app.clone();
    before["generation"] = json!(2);
    before["spec"]["services"]["demo-api"]["image"] = json!("ghcr.io/org/demo-api:v1");
    let mut io = Mock::new(vec![
        (200, before),
        (200, f.app.clone()),
        (200, f.status.clone()),
        (200, f.app.clone()),
    ]);
    f.run(&mut io, None).unwrap();
    let written = io.written();
    assert_eq!(written.len(), 1);
    let spec = &written[0].1;
    assert_eq!(spec["addons"], json!({"mongodb":{}}));
    let api = &spec["services"]["demo-api"];
    assert!(api["addon_env"].get("redis").is_none());
    assert_eq!(
        api["env"],
        json!({"EVENT_STORE_PROVIDER":"mongo","CUSTOM":"unchanged"})
    );
}
