# 把应用部署到 chrono-cd

派生仓的 GitHub Actions 构建并推送两个 Linux amd64 镜像。开发者在本机用自己的 NyxID 登录，把本次构建的镜像交给 chrono-cd。仓库里的 `app.config.json` 随 API 镜像发布。

## 首次上线

1. 在自己的仓库打开 **Actions → Publish Nyx app → Run workflow**，选择要发布的分支。填项目名 `project` 和应用名 `app`。个人应用留空 `org_id`。组织应用填写自己的 NyxID 组织 UUID，使用具有该组织管理员角色的账号。项目会随第一个应用创建。
2. 打开成功运行的 **Summary**。复制第一段命令，在本机登录 NyxID，并用 GitHub CLI 下载这次运行的 `app.json` 和 `images.patch.json`。已登录的账号可直接下载。浏览器也可从该运行的 **Artifacts** 下载并解压到 Summary 列出的目录。工件保留 7 天。[NyxID CLI 安装](https://github.com/ChronoAIProject/NyxID/blob/main/skills/INSTALL.md) · [GitHub CLI](https://cli.github.com/)
3. 如果 GHCR 的两个包是私有包，在本机运行 `nyxid connect github --scope read:packages`，连接有包读取权限的 GitHub 账号。公开包可直接部署。该连接取决于平台启用 GitHub 凭据转发。平台也支持在创建请求的本机私有副本里传入 `registry_credential`。[chrono-cd 私有镜像凭据](https://github.com/ChronoAIProject/chrono-cd/blob/ea32caa9df85037e598eb231cfd330cc9dca31c9/docs/protocol/api.md)
4. 复制 Summary 的 **首次创建** 命令。它带上本次指定的项目、应用和组织，以 `PUT` 提交完整规格。请求头 `If-Match:0` 保护已有应用。出现 `409 stale_generation` 时核对应用名和归属，如果是要升级自己的现有应用，使用 **更新已部署应用的两个镜像** 命令。
5. 在响应的 `url` 查看应用。以 Summary 中的 **查看本次部署的集群状态** 命令读取 `/status`，确认 `phase: ready`、两个服务有就绪副本、`route.serving: true`。访问同一域名的 `/api/app` 可核对本次发布的名称、布局和配色。

项目名和应用名接受 1–40 位小写字母、数字和内部连字符。应用名须在个人或组织范围内唯一，平台另有保留名。`nyxid proxy request chrono-cd api/v1/account --output json` 可查看部署权限、配额及组织 ID。

## 更新与恢复

下次发布，在 **Publish Nyx app** 选择相同的项目、应用和组织。下载新运行的规格，再执行 Summary 的更新命令。`PATCH` 只提交两个服务的 `image`，保留线上增加的环境变量、服务、资源和密钥声明。需要恢复某次发布时，可向相同目标提交那次成功运行的 `images.patch.json`。旧摘要须仍可从 GHCR 拉取。

请求超时或返回 apply 错误时，先按本次运行 Summary 给出的路径查询应用及 `/status`。应用视图中的 `spec.services` 给出期望镜像，状态里的 `pods[].app_container.image_id` 给出运行中的镜像。用运行的两个摘要核对后再决定是否更新。[chrono-cd 应用与状态协议](https://github.com/ChronoAIProject/chrono-cd/blob/ea32caa9df85037e598eb231cfd330cc9dca31c9/docs/protocol/api.md)

## 服务

| 服务 | 公网路径 | 容器端口 | 探针 |
| --- | --- | --- | --- |
| web | `/` | 8080 | `/healthz` |
| api | `/api` | 8080 | `/api/healthz` |

网页使用同源 `/api`，chrono-cd 按最长前缀路由。两个容器使用数字非 root 用户。构建标签记录 Git 提交，部署请求引用本次推送返回的 `@sha256:…`。服务名通常是 `<app>-web` 和 `<app>-api`。长应用名及平台保留的服务名前缀使用从应用名派生的短名，具体以工件内的键为准。[metaverse 的双服务部署](https://github.com/ChronoAIProject/chrono-metaverse/tree/bc8f94b1e3408d65c59ba92bf1a87f7f923ce180/infra/chrono-cd)
