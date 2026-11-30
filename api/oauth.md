# Sign visitors in with NyxID

**English** · [简体中文](oauth.zh.md)

**Account → Sign in with NyxID** uses OpenID Connect's authorization code flow. After sign-in the page shows the user identity NyxID confirmed. Each deployment registers its own OAuth client. Agents calling the API through NyxID use a separately registered connection. [API registration](README.md)

## Register an OAuth client

Set `APP_URL` to the HTTPS site origin returned by chrono-cd, without the trailing slash. For an organization app add `--org <your organization UUID>` to the registration command. Sign in to the NyxID CLI and use the same Bash session for the commands on this page so the variables and temporary directory stay available.

```bash
set +x
umask 077
oauth_dir=$(mktemp -d)
nyxid developer-app create --name 'My Nyx app' --client-type confidential \
  --redirect-uri "$APP_URL/api/auth/nyxid/callback" --allowed-scopes 'openid profile' \
  --delegation-scopes '' --broker-capability false --terminal --output json > "$oauth_dir/client.json"
```

`id` is the public client ID. Store the `client_secret` with the API. The official NyxID provider supports S256 PKCE, RS256 signatures and `client_secret_post`. For a self-hosted NyxID instance, set `NYXID_OAUTH_DISCOVERY_URL` on the API to its HTTPS discovery document.

## Configure chrono-cd

Set `CD_PROJECT`, `CD_APP` and `API_SERVICE` to your deployment values. The API service is the one with route `/api` in the create artifact. Set `CD_ORG` for an organization app. The following commands store two secrets, read the current generation and secret names, then merge the client's public configuration and declarations into the service spec.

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

Move the secrets you need to keep to your secrets manager, then remove the temporary files. Rotating the cookie key invalidates existing browser sessions. If CI/CD is enabled, refresh the deployment credential's scope against the new spec. [Deployment credential scope](../infra/chrono-cd/credentials.md)

Open `/en/#account`, complete sign-in, check the displayed account, then choose **Sign out**. The API verifies state, nonce and signature, and stores the subject and available display name in an encrypted HttpOnly cookie. Sessions last up to one hour, bounded by the ID token expiry. Signing out clears the site's session for that browser. Local development can use `PUBLIC_BASE_URL=http://localhost:5173` with the exact corresponding callback registered on a test client.
