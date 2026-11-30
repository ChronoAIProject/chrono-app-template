# Register your API with NyxID

**English** · [简体中文](README.zh.md)

Agents can read your app's published configuration and their verified identity through NyxID. The service describes both operations at `GET /api/openapi.json`. When adding business operations, update the HTTP handler and OpenAPI definition in the same change. [HTTP routes](src/app.mjs) · [OpenAPI definition](src/openapi.json) · [Browser sign-in](oauth.md)

## Register the connection

Set `APP_URL` to the HTTPS origin in chrono-cd's deployment response, without the trailing slash. Choose a `SERVICE_SLUG`. Use `nyxid service list --output json` to check for an existing connection with that slug and endpoint. You can configure an existing connection directly. For a new organization connection, get its UUID from `nyxid org list --output json` and add `--org <organization UUID>` to the add command. [Deploy your app](../infra/chrono-cd/README.md)

```sh
nyxid service add --custom --slug "$SERVICE_SLUG" --label "$SERVICE_SLUG" \
  --endpoint-url "$APP_URL" --openapi-spec-url "$APP_URL/api/openapi.json" \
  --auth-method none --output json
nyxid catalog endpoints "$SERVICE_SLUG" --output json
```

Save the creation response's `id` as `SERVICE_ID`. Discovery should show `GET /api/app` and `GET /api/v1/me`. Run `nyxid proxy request "$SERVICE_SLUG" api/app --via-service "$SERVICE_ID" --output json` to check the deployed name, layout and theme.

Sign in to NyxID as the connection's owner or an organization admin. Open `https://nyxid.ai/keys/<SERVICE_ID>`. The console’s authenticated connection API accepts the JWT propagation settings. In that console page's developer tools, replace the two example values and run the request. A successful response returns HTTP 200, your connection ID, `jwt` and your app's HTTPS origin as the audience. [NyxID connection API](https://github.com/ChronoAIProject/NyxID/blob/898fdf245d7d5b1f0bfb3ae9a00f2e659579133e/backend/src/handlers/keys.rs) · [Console authentication](https://github.com/ChronoAIProject/NyxID/blob/34d0fed24694e82b33c22e73a63527e1b6b59d06/frontend/src/lib/api-client.ts)

```js
const serviceId = 'your connection UUID';
const audience = 'your HTTPS app origin';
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

## Configure and verify the API

Use Bash, curl and jq on your machine. Set `APP_SPEC` to the release artifact's `app.json` file and `CD_APP_PATH` to the application path shown in the workflow Summary. Organization paths include `?org_id=…`. Keep `APP_URL`, `SERVICE_ID` and `SERVICE_SLUG` from registration. Use the discovery document of the NyxID instance that owns the connection. The following example uses the official instance.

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

Once chrono-cd reports the API ready, request your identity through the connection. The response contains the calling NyxID `subject` and the registered `serviceId`.

```sh
nyxid proxy request "$SERVICE_SLUG" api/v1/me --via-service "$SERVICE_ID" --output json
```

A direct request to a configured `/api/v1/me` returns 401. With all four identity environment variables unset it returns 503, while public pages and configuration remain available. The example keeps up to 10,000 unexpired assertion IDs in the API process for replay detection. One-time writes across restarts or replicas require shared atomic replay protection. [NyxID assertion claims](https://github.com/ChronoAIProject/NyxID/blob/34d0fed24694e82b33c22e73a63527e1b6b59d06/backend/src/services/identity_service.rs) · [Metaverse verifier](https://github.com/ChronoAIProject/chrono-metaverse/blob/bc8f94b1e3408d65c59ba92bf1a87f7f923ce180/api/crates/metaverse-api/src/auth/jwt.rs)
