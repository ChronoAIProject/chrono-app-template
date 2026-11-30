# 把自己的 API 接入 NyxID

应用上线后，Agent 可以通过 NyxID 读取应用配置和当前调用者的身份。服务在 `GET /api/openapi.json` 发布这两个操作。新增业务接口时，在同一提交中更新路由和操作说明。[HTTP 路由](src/app.mjs) · [OpenAPI 定义](src/openapi.json)

## 登记自己的连接

从 chrono-cd 部署响应的 `url` 复制应用根地址到 `APP_URL`，去掉末尾的斜杠。为自己的连接选一个 `SERVICE_SLUG`。在已登录的终端执行以下命令，组织连接在添加命令末尾加 `--org <组织 UUID>`。[部署步骤](../infra/chrono-cd/README.md)

```sh
nyxid service add --custom --slug "$SERVICE_SLUG" --label "$SERVICE_SLUG" \
  --endpoint-url "$APP_URL" --openapi-spec-url "$APP_URL/api/openapi.json" \
  --auth-method none --output json
nyxid service list --output json
```

在列表中找到该连接的 `id`，记为 `SERVICE_ID`。把应用的 HTTPS 根地址用作 JWT audience。

登录创建该连接的 NyxID 网页控制台，在**控制台站点**的浏览器开发者工具中运行下面的请求。替换两处示例值。请求使用控制台当前会话调用 `PUT /api/v1/user-services/{service_id}`。成功返回 200，日志应显示该连接的 ID、`jwt` 和你填写的 audience。[NyxID 自助连接更新接口](https://github.com/ChronoAIProject/NyxID/blob/34d0fed24694e82b33c22e73a63527e1b6b59d06/backend/src/handlers/user_services_handler.rs) · [控制台认证请求](https://github.com/ChronoAIProject/NyxID/blob/34d0fed24694e82b33c22e73a63527e1b6b59d06/frontend/src/lib/api-client.ts)

```js
const serviceId = '替换为该连接的 UUID';
const audience = '替换为自己的 HTTPS 应用根地址';
const response = await fetch('/api/v1/user-services/' + encodeURIComponent(serviceId), {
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
nyxid proxy request "$SERVICE_SLUG" api/v1/me --via-service "$SERVICE_ID" --output json
```

直接访问配置完成的 `/api/v1/me` 会返回 401。四个身份环境变量均未设置时，该接口返回 503，公开页面和配置接口仍可使用。示例在单个 API 进程内对已验证断言的 `jti` 去重，至多保留 10,000 个未过期记录。跨重启或跨副本的一次性写操作需要共享的原子去重存储。[NyxID 签名字段](https://github.com/ChronoAIProject/NyxID/blob/34d0fed24694e82b33c22e73a63527e1b6b59d06/backend/src/services/identity_service.rs) · [metaverse 验签实现](https://github.com/ChronoAIProject/chrono-metaverse/blob/bc8f94b1e3408d65c59ba92bf1a87f7f923ce180/api/crates/metaverse-api/src/auth/jwt.rs)
