//! Generate the application manifest and update patch for a pair of tested images.
use crate::target_policy;
use anyhow::{ensure, Context, Result};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::LazyLock;

static REPOSITORY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9_-]*/[A-Za-z0-9_.-]+$").unwrap());
static REGISTRY_COMPONENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9]+(?:[._-][a-z0-9]+)*$").unwrap());
static ORG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Fa-f0-9]{8}-(?:[A-Fa-f0-9]{4}-){3}[A-Fa-f0-9]{12}$").unwrap()
});

#[derive(Debug, Clone)]
pub struct Target {
    pub repository: String,
    pub project: String,
    pub app: String,
    pub org: String,
    pub image_prefix: String,
    pub prefix: String,
    pub app_path: String,
    pub status_path: String,
}

// verus-boundary 1dbda58313751194bc9fdb2f1428583a8eda60f75f2be8e4aa9bf0ef7ca516cb Hashes the registry or service label using the SHA-256 library and encodes its prefix.
fn hashed_name(name: &str) -> String {
    format!(
        "app-{:.16}",
        format!("{:x}", Sha256::digest(name.as_bytes()))
    )
}

// verus-boundary 6392b1c26d5b08edcfed5424aff1394a71b048ec3ca7ee5fde588fa75dfd2ba2 Parses the GHCR and NyxID formats, calls dns_label, app_name and hash_service_prefix, and renders the selected names and paths.
pub fn deployment_target(repository: &str, project: &str, app: &str, org: &str) -> Result<Target> {
    ensure!(
        target_policy::dns_label(project.as_bytes()),
        "project 必须是 1–40 位小写 DNS 标签"
    );
    ensure!(
        target_policy::app_name(app, target_policy::dns_label(app.as_bytes())),
        "app 无效或属于平台保留名"
    );
    ensure!(
        org.is_empty() || ORG.is_match(org),
        "org_id 必须是 NyxID 组织 UUID"
    );
    ensure!(
        REPOSITORY.is_match(repository),
        "repository 必须是 GitHub 的 owner/repo"
    );
    let normalized = repository.to_ascii_lowercase();
    let (owner, repo) = normalized
        .split_once('/')
        .context("missing repository owner")?;
    ensure!(REGISTRY_COMPONENT.is_match(owner), "GHCR 所有者名称无效");
    let package = if REGISTRY_COMPONENT.is_match(repo) {
        repo.to_owned()
    } else {
        hashed_name(repo)
    };
    let prefix = if target_policy::hash_service_prefix(app.len(), app.starts_with("tenant-")) {
        hashed_name(app)
    } else {
        app.to_owned()
    };
    let base = format!("api/v1/projects/{project}/apps/{app}");
    let scope = if org.is_empty() {
        String::new()
    } else {
        format!("?org_id={org}")
    };
    Ok(Target {
        repository: repository.into(),
        project: project.into(),
        app: app.into(),
        org: org.into(),
        image_prefix: format!("ghcr.io/{owner}/{package}"),
        prefix,
        app_path: format!("{base}{scope}"),
        status_path: format!("{base}/status{scope}"),
    })
}

// verus-boundary 5fea456db36a30c2595cf38f26cf18e64ffc5a9147a4ce86ac93e830ebfe2e82 Reads the deployment workflow environment and passes it to deployment_target.
pub fn target_from_environment() -> Result<Target> {
    deployment_target(
        &env::var("GITHUB_REPOSITORY")?,
        &env::var("CD_PROJECT")?,
        &env::var("CD_APP")?,
        &env::var("CD_ORG").unwrap_or_default(),
    )
}

// verus-boundary 5195cfb44e0500b1b9bb542d4fceafcd13ace2e5b216ce96df488d59467a31f8 Serializes the managed service image and the API organization into chrono-cd JSON.
pub fn service_update(target: &Target, kind: &str, image: &str) -> Value {
    let mut service = json!({"image":image});
    if kind == "api" && !target.org.is_empty() {
        service["env"] = json!({"NYXID_ORG_ID":target.org});
    }
    service
}

// verus-boundary ab44954bb33046ac89d878181fb48ecf6ce9034ae6a9301932a655c95b99b6b2 Encodes the two chrono-cd manifests from service_update and the digests checked by sha256_hex.
pub fn image_specs(target: &Target, digests: &Value) -> Result<(Value, Value)> {
    let mut create = json!({"addons":{"mongodb":{}}, "services":{}});
    let mut update = json!({"services":{}});
    if !target.org.is_empty() {
        create["target_org_id"] = json!(target.org);
    }
    for (kind, route, health) in [("web", "/", "/healthz"), ("api", "/api", "/api/healthz")] {
        let digest = digests[kind].as_str().unwrap_or_default();
        ensure!(
            digest
                .strip_prefix("sha256:")
                .is_some_and(|hex| target_policy::sha256_hex(hex.as_bytes())),
            "{kind} 缺少有效的镜像摘要"
        );
        let name = format!("{}-{kind}", target.prefix);
        let image = format!("{}-{kind}@{digest}", target.image_prefix);
        let mut service = service_update(target, kind, &image);
        let patch = service.clone();
        service["port"] = json!(8080);
        service["routes"] = json!([route]);
        service["health_path"] = json!(health);
        if kind == "api" {
            service["addon_env"] =
                json!({"mongodb":{"uri":"MONGODB_URI","database":"MONGODB_DATABASE"}});
        }
        create["services"][&name] = service;
        update["services"][&name] = patch;
    }
    Ok((create, update))
}

// verus-boundary 9e1903587e467f81972bb4bc4e6a41ab2a908df13323488c06f2e29f86f62f81 Reads image references from JSON and checks structural equality against the authoritative output of image_specs.
pub fn manifest_digests(target: &Target, manifest: &Value) -> Result<Value> {
    let mut digests = json!({});
    for kind in ["web", "api"] {
        let name = format!("{}-{kind}", target.prefix);
        if let Some((_, digest)) = manifest["services"][name]["image"]
            .as_str()
            .and_then(|image| image.split_once('@'))
        {
            digests[kind] = json!(digest);
        }
    }
    let (expected, _) = image_specs(target, &digests)?;
    ensure!(
        manifest == &expected,
        "The build manifest does not match the target repository, app or organization"
    );
    Ok(digests)
}

// verus-boundary ee7ab8a14a6a0c4bc5127bd8b6e49d94f45155e60f05a5c6b7d6529b6db306f5 Appends a GitHub Actions output or summary to its workflow-provided file.
fn append(path: impl AsRef<Path>, value: &str) -> Result<()> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(value.as_bytes())?;
    Ok(())
}

// verus-boundary 93dca750f0ec648402b98e738869ea04d3ab1bb861e1e0bd9ae96ff8b7645757 Reads the Actions command, digests and environment and writes the rendered manifests and summary.
pub fn run(args: &[String]) -> Result<()> {
    let target = target_from_environment()?;
    match args {
        [cmd] if cmd == "prepare" => {
            return append(
                env::var("GITHUB_OUTPUT")?,
                &format!("prefix={}\n", target.image_prefix),
            );
        }
        [cmd] if cmd == "manifest" => {}
        _ => anyhow::bail!("usage: release prepare|manifest"),
    }
    let digests = json!({"web":env::var("WEB_DIGEST")?, "api":env::var("API_DIGEST")?});
    let (create, update) = image_specs(&target, &digests)?;
    let dir = Path::new(&env::var("RUNNER_TEMP")?).join("chrono-cd");
    fs::create_dir_all(&dir)?;
    for (name, value) in [("app.json", create), ("images.patch.json", update)] {
        fs::write(
            dir.join(name),
            format!("{}\n", serde_json::to_string_pretty(&value)?),
        )?;
    }
    let summary = env::var("GITHUB_STEP_SUMMARY")?;
    let Target {
        project,
        app,
        app_path,
        status_path,
        repository,
        ..
    } = &target;
    if env::var("GITHUB_EVENT_NAME").as_deref() == Ok("push") {
        return append(
            summary,
            &format!("\n已生成 {project} / {app} 的镜像规格。部署结果见本次运行的 deploy 作业。\n"),
        );
    }
    let id = env::var("GITHUB_RUN_ID")?;
    let attempt = env::var("GITHUB_RUN_ATTEMPT")?;
    let local = format!("chrono-cd-{id}-{attempt}");
    append(
        summary,
        &format!(
            r#"## 部署到 {project} / {app}

在本地登录自己的 NyxID，下载本次构建的规格。

```sh
nyxid login
gh run download {id} --repo {repository} --name chrono-cd-{attempt} --dir {local}
```

首次创建

```sh
nyxid proxy request chrono-cd '{app_path}' --method PUT --header 'If-Match:0' --data @{local}/app.json --output json
```

更新已部署应用的两个镜像

```sh
nyxid proxy request chrono-cd '{app_path}' --method PATCH --data @{local}/images.patch.json --output json
```

查看本次部署的集群状态。应用网址位于创建或更新响应的 `url` 字段。

```sh
nyxid proxy request chrono-cd '{status_path}' --output json
```
"#
        ),
    )
}
