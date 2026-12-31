# 把自己的 API 接入 NyxID

[English](README.md) · **简体中文**

应用上线后，Agent 可以通过 NyxID 读取应用配置和当前调用者的身份。将 `GET /api/nyxid/openapi.json` 登记到 NyxID，Agent 即可发现 OpenAPI 中允许公开调用或接受代理签名身份的操作。门户提供的 `GET /api/openapi.json` 是完整 HTTP 参考，也包含需要浏览器会话的操作。新增业务接口时，在同一提交中更新路由和操作说明。[HTTP 路由](src/main.rs) · [OpenAPI 定义](src/catalog.rs)

需要让访客在网页上登录，见[浏览器 OAuth 客户端配置](oauth.zh.md)。

开启 [Agent 任务](../docs/reports.zh.md)后，两个接口目录会同时展示组织讨论统计的列表、申请和操作接口。首次启用时没有任何角色或服务账号获得访问权。

## 组织权限

组织应用首次创建和更新时，发布流程都会将部署组织 ID 写入 API 的 `NYXID_ORG_ID`。已有应用若使用精确限定请求体的部署密钥，升级模板后请在首次自动发布前，按当前线上配置刷新该密钥的范围。[刷新部署密钥](../infra/chrono-cd/credentials.zh.md)启用 NyxID 浏览器登录后，部署组织的管理员可从账户页进入「组织权限」，或直接打开 `/zh/admin`。后台显示当前角色、每项操作允许的角色，以及生效规则来自代码还是数据库。

在 `src/permissions.rs` 中定义操作 ID 和默认角色，将操作加入 `ACTIONS`，并在对应业务处理函数中把已核验的组织和角色交给 `permissions::allowed`。组织管理员在网页保存修改后，API 按组织 ID 将覆盖项写入 MongoDB 的 `organizationPermissions` 集合。每次操作都读取已保存的策略。允许角色为空时，该操作对所有角色关闭；恢复代码默认值会移除对应覆盖项。

若代理操作允许两个组且要求一项权限，将操作的 `proxyCondition` 设为 `{"groups":["reviewers","editors"],"permissions":["draft:read"]}`。签名主体须属于其中任一组，且拥有这项权限。网页和代理调用均须满足组织角色和资源访问要求，代理调用还须匹配签名声明。放行两种路径时，可以发送 `{"anyOf":[{"groups":["editors"],"permissions":["draft.write"]},{"groups":["on-call"],"permissions":["release.approve"]}]}`。编辑组须拥有草稿写权限，值班组须拥有发布批准权限。组和权限必须在同一条路径内匹配。仅修改角色时省略 `proxyCondition` 即可保留条件，发送 `null` 可以移除条件。

管理员展开声明选择器时，编辑器才请求 `GET /api/v1/admin/permissions/claim-options`。API 使用现有保密 OAuth 客户端和该管理员的浏览器授权，向 NyxID 公布的令牌内省端点读取该账号的角色、组和权限。编辑器还会列出本站策略对同一字段已保存的值。业务请求在应用内检查本次代理调用携带的已验签声明。[身份与 Agent Key](../docs/identity.zh.md)

## 登记自己的连接

从 chrono-cd 部署响应的 `url` 复制应用根地址到 `APP_URL`，去掉末尾的斜杠。为自己的连接选一个 `SERVICE_SLUG`。先用 `nyxid service list --output json` 查找对应的 slug 和 `endpoint_url`。已有连接先等新地址部署就绪，再用该连接的 ID 运行 `nyxid service update "$SERVICE_ID" --openapi-spec-url "$APP_URL/api/nyxid/openapi.json"`，沿用原连接 ID 和授权。创建组织连接时，先用 `nyxid org list --output json` 查出自己管理的组织，在添加命令末尾加 `--org <组织 UUID>`。[部署步骤](../infra/chrono-cd/README.zh.md)

```sh
nyxid service add --custom --slug "$SERVICE_SLUG" --label "$SERVICE_SLUG" \
  --endpoint-url "$APP_URL" --openapi-spec-url "$APP_URL/api/nyxid/openapi.json" \
  --auth-method none --output json
nyxid catalog endpoints "$SERVICE_SLUG" --output json
```

创建响应中的 `id` 是 `SERVICE_ID`。端点列表应包含 `GET /api/app`、`GET /api/v1/me` 和已发布的讨论读取、发帖、回复及修改操作。用 `nyxid proxy request "$SERVICE_SLUG" api/app --via-service "$SERVICE_ID" --output json` 核对部署的名称、布局和配色。把同一 HTTPS 应用根地址用作 JWT audience。

在 NyxID 网页登录该连接的个人账号或所属组织的管理员账号，打开连接详情 `https://nyxid.ai/keys/<SERVICE_ID>`。CLI 0.71 没有用于设置身份传播模式和 audience 的选项。在**该控制台页面**的浏览器开发者工具中执行下面的请求，替换两处示例值。请求使用控制台当前会话调用 `PUT /api/v1/keys/{service_id}`。成功返回 200，日志应显示该连接的 ID、`jwt` 和你填写的 audience。[NyxID 自助连接更新接口](https://github.com/ChronoAIProject/NyxID/blob/898fdf245d7d5b1f0bfb3ae9a00f2e659579133e/backend/src/handlers/keys.rs) · [控制台认证请求](https://github.com/ChronoAIProject/NyxID/blob/34d0fed24694e82b33c22e73a63527e1b6b59d06/frontend/src/lib/api-client.ts)

```js
const serviceId = '替换为该连接的 UUID';
const audience = '替换为自己的 HTTPS 应用根地址';
const response = await fetch('/api/v1/keys/' + encodeURIComponent(serviceId), {
  method: 'PUT',
  credentials: 'same-origin',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({
    identity_propagation_mode: 'jwt',
    identity_jwt_audience: audience,
    forward_access_token: false
  })
});
const result = await response.json();
console.log(response.status, result.id, result.identity_propagation_mode, result.identity_jwt_audience);
```

同一部署可用 `NYXID_ADDITIONAL_SERVICE_IDS` 指定额外组织连接的 ID，以英文逗号分隔。账户页继续使用主连接 `NYXID_SERVICE_ID`。在每个连接上配置本站 JWT 受众。需要管理组织讨论时，在连接上启用 `account:read` 委托。API 核对签名主体、被委托账号的活跃状态和当前组织角色。

## 为个人用户开放添加入口

由 NyxID 目录维护者登记本部署的 HTTPS 根地址，同时用作服务目标和 JWT 受众。启用 JWT 身份传递，选择无上游凭据，关闭访问令牌转发，登记发现地址 `/api/nyxid/openapi.json`。发布时核对使用人群。公开的无凭据服务可能在任何用户列出连接时自动配置。私有条目可通过 `developer_app_ids` 关联本站的 OAuth 客户端，为已同意该客户端的用户配置连接。[NyxID 自动配置规则](https://github.com/ChronoAIProject/NyxID/blob/0b238d0052deb0d2bdeab3feb20985e195361df3/backend/src/services/unified_key_service.rs#L1840)

在 API 服务的环境配置中设置 `NYXID_CATALOG_SLUG` 和 `NYXID_CATALOG_SERVICE_ID`，分别填写已发布条目的 slug 和规范 ID。已有自定义连接继续使用原 `NYXID_SERVICE_ID`。仅使用目录的新部署可将它填为同一个目录 ID。API 为每个受信任 ID 核对签名、受众和断言重放。重启后，`GET /api/app` 返回 `agentService.catalogSlug`，用官方 NyxID 登录的用户可从「账户」主动接入。API 核对当前主体和个人连接，再引导用户前往 NyxID。用普通账号从该入口验证完整流程。新用户的个人连接 UUID 用于授权自己的 Key。通过该连接访问 `/api/v1/me`，返回的 `serviceId` 应为目录 ID。

## 配置 API 并验证调用

以下命令在本机的 Bash 中执行，需要 curl 和 jq。使用服务连接所属 NyxID 实例的公开 OIDC 文档。官方实例的文档位于 `https://api.nyxid.ai/.well-known/openid-configuration`。将 `APP_SPEC` 设为本次发布工件中 `app.json` 的路径，`CD_APP_PATH` 设为运行 Summary 中的应用操作路径，组织路径须保留 `?org_id=…`。先把上一步的应用根地址、连接 ID 和 slug 分别赋给 `APP_URL`、`SERVICE_ID` 和 `SERVICE_SLUG`。

```bash
(
set -euo pipefail
DISCOVERY=$(curl -fsS https://api.nyxid.ai/.well-known/openid-configuration)
API_SERVICE=$(jq -er '.services | to_entries[] | select(.value.routes == ["/api"]) | .key' "$APP_SPEC")
ISSUER=$(jq -er '.issuer' <<< "$DISCOVERY")
JWKS=$(jq -er '.jwks_uri' <<< "$DISCOVERY")
jq -n --arg service "$API_SERVICE" --arg issuer "$ISSUER" --arg keys "$JWKS" \
  --arg aud "$APP_URL" --arg id "$SERVICE_ID" \
  '{services:{($service):{env:{NYXID_JWT_ISSUER:$issuer,NYXID_JWKS_URL:$keys,NYXID_JWT_AUDIENCE:$aud,NYXID_SERVICE_ID:$id}}}}' |
  nyxid proxy request chrono-cd "$CD_APP_PATH" --method PATCH --data - --output json
)
```

chrono-cd 报告新 API 副本就绪后，使用该连接读取身份。响应里的 `subject` 是当前调用者的 NyxID 主体，`serviceId` 应与你登记的 `SERVICE_ID` 相同。

```sh
nyxid mcp discover --output json | jq --arg slug "$SERVICE_SLUG" --arg id "$SERVICE_ID" '.services[] | select(.service_slug == $slug and .service_id == $id) | .endpoints[] | {method, path}'
nyxid proxy request "$SERVICE_SLUG" api/v1/me --via-service "$SERVICE_ID" --output json
nyxid proxy request "$SERVICE_SLUG" 'api/v1/threads?space=public' --via-service "$SERVICE_ID" --output json
```

使用调用方 Agent 的凭据检查 MCP 发现结果。公开列表返回 `threads` 数组，空数组也是有效结果。允许访问该连接及其写操作的 Agent Key 可以用已核验的主体创建私有话题，再用返回的 ID 回复或修改。编辑已有内容时，先读取当前可见范围，并在请求中填写 `expectedVisibility`。下面的示例创建私有话题并添加第一条回复。

```bash
THREAD_ID=$(nyxid proxy request "$SERVICE_SLUG" api/v1/threads --via-service "$SERVICE_ID" \
  --method POST --header 'Content-Type:application/json' --data '{"ownerType":"personal","visibility":"private","title":"Draft","body":"First version"}' \
  --output json | jq -er '.thread.id') &&
nyxid proxy request "$SERVICE_SLUG" "api/v1/threads/$THREAD_ID/comments" --via-service "$SERVICE_ID" \
  --method POST --header 'Content-Type:application/json' --data '{"body":"First reply","expectedVisibility":"private"}' --output json
```

直接访问配置完成的 `/api/v1/me` 会返回 401。四个身份环境变量均未设置时，该接口返回 503，公开页面和配置接口仍可使用。[NyxID 签名字段](https://github.com/ChronoAIProject/NyxID/blob/34d0fed24694e82b33c22e73a63527e1b6b59d06/backend/src/services/identity_service.rs)

## 断言状态恢复

所有 API 副本连接同一个领取存储。签发方、受众、服务和断言编号共同构成唯一键。只有存储确认持久写入且断言仍有效，API 才接受请求。重启后直接使用这些记录。

通过 `EVENT_STORE_PROVIDER=redis` 和 `REDIS_URL` 选择 Redis。使用 Redis 7.2 以上的主节点，启用 AOF 并设置 `maxmemory-policy noeviction`。需要副本刷盘确认时设置 `REDIS_AOF_REPLICAS`，故障切换时提升含已确认写入的副本。通过 `EVENT_STORE_PROVIDER=mongo` 选择应用已有的 MongoDB，每份断言单独一条文档，按多数派日志确认写入，使用 TTL 索引清理。首次领取时 API 核对 Redis 的 AOF 与内存策略。所有副本使用同一 Redis 实例及逻辑库，MongoDB 记录该应用的存储选择。省略 provider 时使用 MongoDB，其他功能仍可独立配置 Redis。

新部署可以直接使用独立键版本。仍在使用事件日志的部署，包括跳过过渡版本的跨版升级，都要先发布双领取镜像。本模板已上线验证的过渡镜像为

`ghcr.io/chronoaiproject/chrono-app-template-api@sha256:93089cfa8e8afc3e22481a2db08c71cf9a8a0d17bf7a9b9fa785c8df70ae6521`

派生应用使用自己的业务镜像，在其中接入过渡版本的双领取实现，保留本应用的路由、断言作用域、数据库和服务配置，并记录实际部署的摘要。核实所有 API Pod 均使用该摘要，退出中的 Pod 已全部离开。从这一时刻起保持过渡版本至少 66 秒，有可测主机时钟偏差时延长等待，然后发布独立键版本。回退到旧事件流版本时，先恢复同一个过渡摘要，核实所有 Pod，等待相同窗口，再切回旧版。[过渡源码](https://github.com/ChronoAIProject/chrono-app-template/tree/f367311b6a06bff2a2b10965e0d9f19ec61610ff) · [模板 Pod 与摘要回执](https://github.com/ChronoAIProject/chrono-app-template/actions/runs/48639952277/job/149491443088)

## 讨论空间

打开 `/zh/discussions` 可进入讨论区。列表、详情和评论读取都根据数据库中保存的话题所有者和可见范围判定。签名代理主体可以按资源权限发帖、回复和修改。浏览器写入时核对已登录会话及本站来源，删除需要该浏览器会话。

| 空间 | 谁能读取 | 谁能参与 |
| --- | --- | --- |
| 公开 | 包括匿名访客在内的所有人 | 任意已登录用户均可回复，包括发布组织之外的用户。 |
| 个人 | 创建者可以读取自己的私有话题。创建者公开的话题任何人可读。 | 创建者管理话题和它的可见范围。 |
| 组织 | 当前组织管理员、成员和只读成员可读取内部话题。已公开的话题任何人可读。 | 成员和管理员可发起、回复内部话题。成员可编辑或删除自己发表的话题。管理员可管理并代表组织公开话题。 |

私有或内部话题已有评论时不能直接改为公开。想保留受限回复时，可另发公开话题。原有受限评论全部删除后，也可以公开原话题。收窄可见范围后，话题和评论同步受限。服务端在每次修改时重新检查当前权限和可见范围，旧标签页同样受此限制。

助手工具匿名读取公开内容时不携带 Cookie。要通过助手读取私有内容或写入，需连接官方 NyxID 中属于当前网页登录用户的个人助手 Key。浏览器发送 `X-Chrono-Expected-Subject` 将获准的请求绑定到已观察的账户。API 检查官方发现地址并与当前已登录主体比较，不匹配时返回 `409 account_changed`。通过助手删除时，页面展示要删除的目标和可见范围，请访客确认。话题修改、评论写入以及由助手发起的删除会使用 `expectedVisibility` 检测可见范围变化。[助手工具怎样核对身份](../docs/identity.zh.md#让助手操作门户)

API 在 MongoDB 的 `discussionThreads` 集合保存话题，每个话题及其评论放在同一文档，使独立 MongoDB 实例也能以原子操作核对可见范围并写入。每个话题最多 1,000 条评论，每条最多 2,000 个 Unicode 码点。空数据库的 `GET /api/v1/threads?space=public` 返回空列表。每次代理调用都核对签名主体。签名主体与所属组织匹配时可读取组织内部话题。需要组织角色的写入还须转发 NyxID 访问令牌，API 核对令牌主体并查询当前成员角色。成员可在组织内部发帖和编辑自己的话题，管理员可以代表组织公开话题。上面的服务登记默认关闭访问令牌转发。网页写入使用浏览器会话。[浏览器 OAuth](oauth.zh.md) · [MongoDB 配置](../infra/chrono-cd/README.zh.md#mongodb)

在 `api/` 目录运行 `cargo test --locked`。启动本地 MongoDB 和启用 AOF 的 Redis 后，运行 `TEST_MONGODB_URI=mongodb://127.0.0.1:27018 TEST_REDIS_URL=redis://127.0.0.1:26379 cargo test --locked -- --ignored` 验证数据库行为。CI 启动这两个服务，再通过实际 API 镜像读取公开话题列表。
