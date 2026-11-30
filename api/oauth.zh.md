# 让访客使用 NyxID 登录

[English](oauth.md) · **简体中文**

示例站的 **Account → Sign in with NyxID** 使用 OpenID Connect 授权码流程。登录成功后，页面显示 NyxID 确认的用户身份。部署自己的应用时，使用自己的 OAuth 客户端；Agent 经代理调用 API 的连接另按[服务注册指南](README.zh.md)登记。

## 注册 OAuth 客户端

将 `APP_URL` 设为 chrono-cd 返回的 HTTPS 站点根地址，末尾去掉斜杠。组织应用在下面的注册命令加入 `--org <自己的组织 UUID>`。已登录 NyxID 的终端可以使用以下命令。请在同一个 Bash 会话中执行本页命令，以便临时目录及变量继续有效。

```bash
set +x
umask 077
oauth_dir=$(mktemp -d)
nyxid developer-app create --name 'My Nyx app' --client-type confidential \
  --redirect-uri "$APP_URL/api/auth/nyxid/callback" --allowed-scopes 'openid profile' \
  --delegation-scopes '' --broker-capability false --terminal --output json > "$oauth_dir/client.json"
```

`id` 是公开的客户端 ID，`client_secret` 只交给 API。官方 NyxID 提供 S256 PKCE、RS256 签名和 `client_secret_post`。自托管 NyxID 可通过 API 环境变量 `NYXID_OAUTH_DISCOVERY_URL` 指向其 HTTPS OIDC 发现文档。

## 配置 chrono-cd

设好自己的 `CD_PROJECT`、`CD_APP`、`API_SERVICE`（创建工件中路由为 `/api` 的服务名），组织应用再设置 `CD_ORG`。在 API 服务存入两项密钥，然后将公开配置和密钥名称加入规格。下例读取当前 generation 和完整密钥名称，保留已有配置。

```bash
(
  set -euo pipefail
  app_path="api/v1/projects/$CD_PROJECT/apps/$CD_APP"
  scope=""
  if [[ -n "${CD_ORG:-}" ]]; then scope="?org_id=$CD_ORG"; fi
  openssl rand -base64 32 > "$oauth_dir/cookie-key"
  jq --rawfile key "$oauth_dir/cookie-key" \
    '{NYXID_OAUTH_CLIENT_SECRET:.client_secret,NYXID_OAUTH_ENCRYPTION_KEY:($key|rtrimstr("\n"))}' \
    "$oauth_dir/client.json" |
    nyxid proxy request chrono-cd "$app_path/services/$API_SERVICE/secrets$scope" \
      --method PUT --data - --output json
  nyxid proxy request chrono-cd "$app_path$scope" --output json > "$oauth_dir/app.json"
  jq --arg svc "$API_SERVICE" --arg origin "$APP_URL" --slurpfile client "$oauth_dir/client.json" \
    '{services:{($svc):{env:{PUBLIC_BASE_URL:$origin,NYXID_OAUTH_CLIENT_ID:$client[0].id},
      secret_keys:(((.spec.services[$svc].secret_keys // []) +
        ["NYXID_OAUTH_CLIENT_SECRET","NYXID_OAUTH_ENCRYPTION_KEY"]) | unique)}}}' "$oauth_dir/app.json" |
    nyxid proxy request chrono-cd "$app_path$scope" --method PATCH \
      --header "If-Match:$(jq -r .generation "$oauth_dir/app.json")" --data - --output json
)
```

将需要留存的密钥移入自己的密钥管理器，然后删除本次临时文件。更换 Cookie 密钥会使既有网页会话失效。若仓库已启用自动部署，按[更新部署 Key 权限](../infra/chrono-cd/credentials.zh.md)从新规格刷新受限权限。

打开 `/zh/#account` 完成授权，确认页面出现账号并尝试 **Sign out**。API 验证 state、nonce 和签名，只把应用所需的主体和可用的姓名写入加密的 HttpOnly Cookie。会话最长一小时，同时受 ID token 到期时间限制。退出操作清除此浏览器的本站会话。只在本地开发时，`PUBLIC_BASE_URL` 可用 `http://localhost:5173`；须在测试客户端登记完全相同的回调地址。
