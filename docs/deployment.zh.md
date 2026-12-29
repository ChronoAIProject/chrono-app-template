# 部署应用

[English](deployment.md) · **简体中文**

在用模板创建的仓库里，将默认配置提交到准备发布的分支。[快速开始](quickstart.zh.md)

## 发布网页和 API 镜像

在自己的仓库打开 **Actions → Publish Nyx app → Run workflow**，选择要发布的分支，填写 `project` 和 `app`。个人应用留空 `org_id`。组织应用填写 NyxID 组织 UUID，并使用拥有该组织管理员角色的 NyxID 账号。 在所选提交上，用 `git rev-parse HEAD` 的完整 SHA 填 `candidate`，用 `git merge-base HEAD origin/默认分支名` 的结果填 `base`。若结果等于 HEAD，填第一父提交 `git rev-parse HEAD^1`。没有父提交时留空 `base` 并勾选 `initial`。

打开成功运行的 **Summary**，执行第一段命令，用 NyxID CLI 登录，再用 `gh` 下载本次运行的 `app.json` 和 `images.patch.json`。也可从本次运行的 **Artifacts** 下载这两个文件。若 GHCR 包为私有包，创建应用前先让 chrono-cd 取得两个镜像的拉取权限。[CLI 安装和私有包访问](../infra/chrono-cd/README.zh.md#首次上线)

## 创建或更新应用

- **首次部署**执行 Summary 中的「首次创建」命令。它用 `PUT` 和 `If-Match:0` 提交完整的 `app.json`。规格同时申请 MongoDB 和禁止淘汰的 Redis。先核对 `redis.enabled` 和 `max_instances`，等待 `addons.redis.state` 达到 `ready`。更新沿用已有绑定。chrono-cd 在部署第一个应用时创建项目。
- **更新已有应用**时，用相同的 `project`、`app` 和 `org_id` 运行 **Publish Nyx app**。在新一次运行的 Summary 执行「更新已部署应用的两个镜像」命令。它用 `PATCH` 提交 `images.patch.json`，替换两个服务镜像。[更新和回退](../infra/chrono-cd/README.zh.md#更新与恢复)

## 验证线上应用

保留创建或更新响应及其 `generation`。执行 Summary 中的状态命令，再用 GET 读取 Summary 中同一应用的路径。对照原响应核对项目、应用、所有者和代次。单看集群状态无法确定代次。集群须满足 `phase: ready` 和 `route.serving: true`。

分别按应用规格核对 Web 和 API 两个服务。

- 固定容量时，实际副本数 `replicas` 须等于配置数量，未配置时默认为 1。
- 自动伸缩时，确认 `autoscaler.found: true` 且上下限与配置一致。CPU HPA 省略 `engine`，自定义指标要求 `engine: keda`。控制器的 `desired_replicas` 必须在范围内，实际副本数须达到该目标。**目标为 5 时，即使当前 2 个副本都已就绪，仍要等待。**

每个服务都要达到 `phase: ready`。`ready`、`updated` 和就绪 Pod 数量都须达到实际副本数。用 `images.patch.json` 中对应服务的摘要逐一核对每个就绪 Pod 的 `app_container.image_id`。仍有退出中或未就绪的 API Pod 时，等它退出或就绪。访问响应 `url` 同域名下的 `/api/app`，核对发布的 `name`、`layout` 和 `theme`。

缺少必要字段时保留原工件和代次。收到完成信号后[按原代次只读复验](../infra/chrono-cd/README.zh.md#更新与恢复)，不要重复写入。代次已变化时停止验收，先确认后续部署。

## 合并后自动部署

首次部署完成后，设置 `CD_PROJECT`、`CD_APP`，组织应用再设置 `CD_ORG`，与已有部署目标保持一致。在 GitHub 的 `production` 环境设置 `CHRONO_CD_API_KEY`。默认分支的发布输入有改动时，Actions 会发布并验证两个镜像。通过 **Deployments → production → View deployment** 打开站点，或在该次运行的 **Summary** 查看已验证的网站 URL、generation 和 revision。[分支规则和部署凭据配置](../infra/chrono-cd/README.zh.md#启用自动部署)

## 按时间窗口比较路由耗时

API 使用单调时钟记录从进入 Axum 中间件到处理器生成响应的毫秒数。Nginx 在请求结束时记录网页请求的秒数，其中可能包含向慢客户端发送数据的时间。API 按路由模板归组，未知路径记作 `unmatched`。网页按 `page`、`asset` 和 `api` 归组。成功探针在默认日志级别下不产生样本。

在已登录的 NyxID CLI 环境中，设置部署的 `CD_PROJECT`、`CD_APP`，组织应用还要设置 `CD_ORG`。从状态返回的服务列表设置 `API_SERVICE` 和 `WEB_SERVICE`。将 `START` 和 `END` 设为相同窗口的 UTC 时间，例如 `2026-12-08T17:00:00Z` 及 `2026-12-08T19:00:00Z`。历史日志保留 90 天，单次查询可跨最多 31 天。

```sh
base="api/v1/projects/$CD_PROJECT/apps/$CD_APP"
scope=${CD_ORG:+org_id=$CD_ORG}
nyxid proxy request chrono-cd "$base/status?$scope" --output json | jq '.services | keys'

latency() {
  service=$1 prefix=$2 unit=$3
  q=$(jq -nr --arg p "$prefix" --arg f "${prefix}duration_${unit}" '
    "* | unpack_json | filter \($p)event:=\"http_request\" AND \($f):* | stats by (\($p)route, \($p)status) count() as samples, sum(\($f)) as total, avg(\($f)) as mean, quantile(0.50, \($f)) as p50, quantile(0.95, \($f)) as p95, max(\($f)) as max | sort by (total desc)" | @uri')
  nyxid proxy request chrono-cd "$base/telemetry/logs?service=$service&start=$START&end=$END&limit=10000&query=$q&$scope" --output json |
    jq --arg unit "$unit" '{start,end,unit:$unit,truncated,groups:.lines}'
}
latency "$API_SERVICE" fields. ms
latency "$WEB_SERVICE" '' s
```

每行统计同一路由、同一状态的所有副本。按累计耗时 `total` 降序查看最耗时间的路由，结合样本数 `samples`、均值 `mean`、中位数 `p50`、尾延迟 `p95` 和最大值判断波动。跨窗口比较时固定服务、单位、窗口长度和状态码。空组表示没有匹配样本；`truncated: true` 表示返回了部分组，可缩小时间窗口或增加路由过滤。
