# 把应用部署到 chrono-cd

[English](README.md) · **简体中文**

派生仓的 GitHub Actions 构建并推送两个 Linux amd64 镜像。首次上线可在本机用自己的 NyxID 登录。配置生产环境后，默认分支由 GitHub Actions 自动更新。仓库里的 `app.config.json` 随 API 镜像发布。

[生产镜像](../../api/Dockerfile)和[本地开发镜像](../local/api.Dockerfile)都由 Cargo 按 [API 清单](../../api/Cargo.toml)和[锁文件](../../api/Cargo.lock)获取 [chrono-app-runtime](https://github.com/ChronoAIProject/chrono-app-runtime/tree/52d947849e89f43cd702556e1184dd4afe92a28c)。首次构建没有缓存时，构建环境需要能访问这个公开 Git 提交。两种镜像均无需单独检出库仓或复制独立演示。升级依赖保留已有 MongoDB 和 Redis 绑定。

## 首次上线

1. 在自己的仓库打开 **Actions → Publish Nyx app → Run workflow**，选择要发布的分支。填项目名 `project` 和应用名 `app`。个人应用留空 `org_id`。组织应用填写自己的 NyxID 组织 UUID，使用具有该组织管理员角色的账号。项目会随第一个应用创建。 在所选提交上，用 `git rev-parse HEAD` 的完整 SHA 填 `candidate`，用 `git merge-base HEAD origin/默认分支名` 的结果填 `base`。若结果等于 HEAD，填第一父提交 `git rev-parse HEAD^1`。没有父提交时留空 `base` 并勾选 `initial`。
2. 打开成功运行的 **Summary**。复制第一段命令，在本机登录 NyxID，并用 GitHub CLI 下载这次运行的 `app.json` 和 `images.patch.json`。已登录的账号可直接下载。浏览器也可从该运行的 **Artifacts** 下载并解压到 Summary 列出的目录。工件保留 7 天。[NyxID CLI 安装](https://github.com/ChronoAIProject/NyxID/blob/main/skills/INSTALL.md) · [GitHub CLI](https://cli.github.com/)
3. 如果 GHCR 的两个包是私有包，在本机运行 `nyxid connect github --scope read:packages`，连接有包读取权限的 GitHub 账号。公开包可直接部署。该连接取决于平台启用 GitHub 凭据转发。平台也支持在创建请求的本机私有副本里传入 `registry_credential`。
4. 复制 Summary 的 **首次创建** 命令。它带上本次指定的项目、应用和组织，以 `PUT` 提交完整规格。请求头 `If-Match:0` 保护已有应用。出现 `409 stale_generation` 时核对应用名和归属，如果是要升级自己的现有应用，使用 **更新已部署应用的两个镜像** 命令。
5. 保留响应并[验证线上应用](../../docs/deployment.zh.md#验证线上应用)。核对同一代次、路由、Web 与 API 的副本目标、就绪 Pod 和镜像摘要。打开响应的 `url`，访问同一域名的 `/api/app`。

项目名和应用名接受 1–40 位小写字母、数字和内部连字符。应用名须在个人或组织范围内唯一，平台另有保留名。`nyxid proxy request chrono-cd api/v1/account --output json` 可查看部署权限、配额及组织 ID。

## 代理身份事件存储

所有 API 副本共用同一 Redis 或 MongoDB 存储领取一次性断言。现有部署先发布双写过渡镜像，核实所有 API Pod 已使用该摘要，等待旧断言过期，再发布独立键镜像。回滚时沿用相同的过渡摘要和有效期窗口。[升级与回滚步骤](../../api/README.zh.md#断言状态恢复)

## Redis

首次创建需 `redis.enabled`、实例配额和平台容量。清单使用 `noeviction`，API 绑定 `REDIS_URL` 和 `REDIS_CA_FILE`。创建受拒先核对权限或配额。实例未就绪时核对 `addons.redis.state` 并使用原 generation 只读复验。禁止为更新重建资源。连接成功无法证明支持可靠队列。启用前见[取舍和恢复](https://github.com/ChronoAIProject/chrono-app-runtime/blob/52d947849e89f43cd702556e1184dd4afe92a28c/README.zh-CN.md)。

## MongoDB

首次创建的规格自动申请 `mongodb` 托管插件。chrono-cd 为该应用开通独立数据库和只能访问该库的用户，将连接 URI 和库名通过 `MONGODB_URI`、`MONGODB_DATABASE` 注入 API 容器。网页通过 HTTP 访问 API。GitHub 无需保存数据库连接凭据。

对于尚未接入 MongoDB 的既有应用，把发布 Summary 给出的请求路径设为 `CD_APP_PATH`，包括组织查询参数。将路由为 `/api` 的服务名设为 `API_SERVICE`。在 Bash 中通过已登录的 NyxID 应用所有者账号，一次性添加绑定。

```bash
(
  set -euo pipefail
  generation=$(nyxid proxy request chrono-cd "$CD_APP_PATH" --output json | jq -er '.generation')
  jq -n --arg api "$API_SERVICE" '{
    addons: {mongodb: {}},
    services: {($api): {addon_env: {mongodb: {uri: "MONGODB_URI", database: "MONGODB_DATABASE"}}}}
  }' | nyxid proxy request chrono-cd "$CD_APP_PATH" --method PATCH \
    --header "If-Match:$generation" --data - --output json |
    jq -e '.addons.mongodb | {database, provisioned_at}'
)
```

已配置连续部署的仓库须按更新后的规格刷新部署 Key 的范围，再发布 API。日常替换镜像会保留插件和数据。在应用视图查看 `addons.mongodb.database` 与 `provisioned_at` 可确认开通结果。平台提供凭据轮换操作，会同步重启使用该凭据的服务。删除应用会释放专属数据库用户，删除时显式指定 `purge=true` 还会清除该应用的数据。若首次申请因容量不足返回 `409 conflict`，请与平台维护方核对插件容量。[配置部署 Key](credentials.zh.md)

本地 `mise run app-dev` 启动项目专用 Compose 集群，MongoDB 7.0.34 单节点副本集分别保存应用和本地 NyxID 的数据库，Redis 8.6.2 启用 AOF。Vite 在 5173 轮转到 3001 至 3003，浏览器和 API 通过共享回环地址访问 13921 的 NyxID 签发方。仅在尚未发出请求且建连失败时换副本。账号端口为 3000。开放的端口均只发布到本机。

镜像名和卷名按 Git 公共目录路径区分。相同仓库的多棵工作树共用测试数据，一次只运行一套集群。Docker 选用本机上下文。要固定上下文，可在 Git 公共目录下的 `chrono-app/dev-cluster/context` 保存一行名称。该目录中的密钥与数据卷必须配套保留。禁止连接生产或预发布数据。

合并涉及身份、并发或恢复的变更前，运行 `mise run app-dev check`，记录候选版本、结果和故障恢复。它会自动创建本机测试身份，验证 A 发起登录、B 回调、C 读取、退出一个账号后另一账号仍可用。随后 12 并发读取 120 次配置，要求全部成功、P95 低于 1 秒。停止 B 并恢复，三个阶段都检查 HTTP 和实时连接首帧。用 `mise run app-dev down` 停止集群并保留数据。

## 启用自动部署

先完成上面的首次上线。在派生仓库配置以下项目，即可让开发者通过合并 PR 发布应用。

| GitHub 设置 | 填写内容 |
| --- | --- |
| Settings → Rules → Rulesets | 目标选默认分支，要求通过 PR 合入，必需状态检查选 GitHub Actions 的 `check`。先运行一次 PR 即可从列表选择这个检查。 |
| Settings → Environments → production | Deployment branches and tags 只允许自己的默认分支。在此环境添加 `CHRONO_CD_API_KEY`。按[创建、限制和轮换部署凭据](credentials.zh.md)获取自己应用的部署 Key。 |
| Settings → Secrets and variables → Actions → Variables | 新建仓库变量 `CD_PROJECT` 和 `CD_APP`。组织应用再添加 `CD_ORG`，值为自己的组织 UUID。变量必须和首次部署的目标一致。 |

每个 PR 都会产生 `check`。它检查本次改动涉及的部分，以及工程工具的首次启动。启用 CD 后，默认分支改动涉及发布输入时，流程会验证两个服务和部署工具，再向 GHCR 发布两个镜像。生产作业从同一次运行下载创建规格，在部署锁内检查是否已有更新的发布提交，用当前 generation 条件更新镜像。GitHub 的 Deployments → production → View deployment 可打开已验收站点，运行 Summary 同时列出 URL 和版本。手动发布保留为首次创建和恢复的入口。

这个仓库将默认分支 `dev` 部署到 ChronoAI 组织下的 `apps / chrono-app-starter`。模板生成的新仓库需要独立设置自己的变量、凭据和分支规则。[在线示例](https://chrono-app-starter-chronoai.apps.nyxid.ai/zh/) · [工作流](../../.github/workflows/publish.yml)

## 更新与恢复

下次发布，在 **Publish Nyx app** 选择相同的项目、应用和组织。下载新运行的规格，再执行 Summary 的更新命令。`PATCH` 更新两个服务的镜像，并为组织应用设置 API 的 `NYXID_ORG_ID`。其余环境变量、服务、资源和密钥声明会保留。需要恢复某次发布时，可向相同目标提交那次成功运行的 `images.patch.json`。旧摘要须仍可从 GHCR 拉取。

chrono-cd 接受写入后，部署作业会记录 generation，等待 8 分钟并读取一次集群状态。若仍处于滚动更新或旧 API Pod 正在退出，作业报告待确认。收到完成信号后，从原运行的工件取出 `app.json`，在原提交和相同部署环境中运行 `CD_VERIFY_GENERATION=N cargo +1.97.0 run --quiet --locked --manifest-path infra/chrono-cd/Cargo.toml -- deploy app.json`，以日志中的 generation 替换 `N`。此模式只读核验。代数已变化或工件与线上镜像不符时，命令会退出并给出诊断。

请求超时或返回 apply 错误时，先按本次运行 Summary 给出的路径查询应用及 `/status`。应用视图中的 `spec.services` 给出期望镜像，状态里的 `pods[].app_container.image_id` 给出运行中的镜像。用运行的两个摘要核对后再决定是否更新。

## 服务

| 服务 | 公网路径 | 容器端口 | 探针 |
| --- | --- | --- | --- |
| web | `/` | 8080 | `/healthz` |
| api | `/api` | 8080 | `/api/healthz` |

网页使用同源 `/api`，chrono-cd 按最长前缀路由。两个容器使用数字非 root 用户。构建标签记录 Git 提交，部署请求引用本次推送返回的 `@sha256:…`。服务名通常是 `<app>-web` 和 `<app>-api`。长应用名及平台保留的服务名前缀使用从应用名派生的短名，具体以工件内的键为准。

### 部署判定的形式化验证

部署与凭据范围命令直接调用 Rust 的目标、镜像和副本判定函数。登记的检查使用严格 Verus 验证生产函数，并用 Rust 行为测试核对 HTTP、命令和故障恢复。

验证覆盖应用、项目、所有者、generation、明确的应用缺失响应、两个服务是否需要更新、就绪副本及其镜像摘要、发布后的 generation 回读，以及部署凭据是否只绑定目标服务和唯一匹配的操作。Rust 适配器提供 HTTP 字段、镜像字符串比较结果与服务列表。行为测试使用模拟响应核对这些输入。实际镜像来源、部署服务、集群观测、Rust 编译和 操作系统属于外部依赖。
