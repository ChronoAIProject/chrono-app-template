# Register your API with NyxID

**English** · [简体中文](README.zh.md)

Agents can read your app's published configuration and their verified identity through NyxID. The service describes these and its discoverable discussion operations at `GET /api/openapi.json`. When adding business operations, update the HTTP handler and OpenAPI definition in the same change. [HTTP routes](src/main.rs) · [OpenAPI definition](src/catalog.rs) · [Browser sign-in](oauth.md)

## Register the connection

Set `APP_URL` to the HTTPS origin in chrono-cd's deployment response, without the trailing slash. Choose a `SERVICE_SLUG`. Use `nyxid service list --output json` to check for an existing connection with that slug and endpoint. You can configure an existing connection directly. For a new organization connection, get its UUID from `nyxid org list --output json` and add `--org <organization UUID>` to the add command. [Deploy your app](../infra/chrono-cd/README.md)

```sh
nyxid service add --custom --slug "$SERVICE_SLUG" --label "$SERVICE_SLUG" \
  --endpoint-url "$APP_URL" --openapi-spec-url "$APP_URL/api/openapi.json" \
  --auth-method none --output json
nyxid catalog endpoints "$SERVICE_SLUG" --output json
```

Save the creation response's `id` as `SERVICE_ID`. Discovery should include `GET /api/app`, `GET /api/v1/me` and the published discussion reads. Run `nyxid proxy request "$SERVICE_SLUG" api/app --via-service "$SERVICE_ID" --output json` to check the deployed name, layout and theme.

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

A direct request to a configured `/api/v1/me` returns 401. With all four identity environment variables unset it returns 503, while public pages and configuration remain available. [NyxID assertion claims](https://github.com/ChronoAIProject/NyxID/blob/34d0fed24694e82b33c22e73a63527e1b6b59d06/backend/src/services/identity_service.rs)

## Assertion recovery

API replicas using the same Redis and MongoDB databases, issuer, audience and service ID share one stream of accepted assertion IDs. A Kameo `ReplayGuard` in each process accepts a claim only after Redis confirms its event on disk at the expected stream revision. The stream allows 10,000 unexpired IDs across replicas. Three requests with fresh assertions occupy three entries. After a restart, the actor restores the MongoDB snapshot and replays later Redis events.

Set the API's `REDIS_URL` to persistent Redis 7.2 or later with AOF and `noeviction`. Local development starts Redis on port 26379 when proxy identity is configured. Supply production credentials as a service secret. Each append runs `XADD` and `WAITAOF` on the same connection and requires a local disk acknowledgement. Set `NYXID_REPLAY_AOF_REPLICAS` to the number of additional replicas that must fsync (default 0). Failover must promote a replica containing all acknowledged events. An uncertain write drops the cached state and returns 503.

After five seconds without a claim, a background task saves the state and stream position to MongoDB with majority journaled acknowledgement. The default retains the complete stream. Each replica with `NYXID_REPLAY_PRUNE_LOGS=true` trims up to 256 covered events from the shared stream per idle pass. Back up the snapshot and its remaining stream together when trimming. Use a dedicated persistent Redis namespace. A stream behind its snapshot or a gap during replay yields 503.

On the first rollout from the in-memory version, earlier claims exist only in the old processes. To maintain single use across this transition, drain the old replicas and let their assertions expire before admitting new traffic.

## Discussion spaces

Visitors use `/en/#discussions`. The API checks each thread's stored owner and visibility for list, detail and comment access. Creating, editing, deleting, publishing and commenting require a signed-in browser session and a request from this app's origin.

| Space | Who can read | Who can participate |
| --- | --- | --- |
| Public | Anyone, including anonymous visitors | Any signed-in person can comment, including people outside the publishing organization. |
| Personal | The owner can open their private threads. Everyone can read personal threads the owner publishes. | The owner manages their thread and its visibility. |
| Organization | Current organization admins, members and viewers can open internal threads. Published threads are public. | Members and admins can start and reply to internal threads. A member can edit or delete their own thread. Admins can manage and publish organization threads. |

An existing private or internal thread with comments cannot become public. To publish the topic while preserving earlier replies, create a new public thread. The original can also be published after all restricted comments have been deleted. Narrowing visibility applies to the thread and its replies together. The API checks visibility and permissions again on every change, including changes made through a stale browser tab.

The Assistant’s public read tools fetch without cookies. To use a private read or a write tool, connect a personal Assistant key belonging to the browser account on the official NyxID service. The browser sends `X-Chrono-Expected-Subject` to bind an authorized request to the account it observed. The API compares it with the current authenticated subject and checks the official discovery authority. A mismatch returns `409 account_changed`. For deletion, the portal asks the visitor to confirm the target and its audience. Thread edits, replies and Assistant deletions use `expectedVisibility` to detect audience changes. [How Assistant tools use identity](../docs/identity.md#let-the-assistant-use-the-portal)

The API stores a thread and its replies in one MongoDB document in `discussionThreads`. A write can check the parent audience and change its content atomically on standalone MongoDB. Each thread holds up to 1,000 comments of up to 2,000 Unicode code points each. On a new empty deployment, `GET /api/v1/threads?space=public` returns an empty list. The API checks signed proxy identities on read operations. An organization-owned key can read a thread that belongs to its verified organization subject. A personal proxy caller needs a NyxID access token for the same subject to prove membership for an internal read. The service registration above keeps access-token forwarding disabled. Interactive writes use the browser session. [Browser OAuth setup](oauth.md) · [MongoDB provisioning](../infra/chrono-cd/README.md#mongodb)

From the `api/` directory run `cargo test --locked`. With local MongoDB and AOF-enabled Redis running, use `TEST_MONGODB_URI=mongodb://127.0.0.1:27018 TEST_REDIS_URL=redis://127.0.0.1:26379 cargo test --locked -- --ignored` for database acceptance. CI provisions both services and also reads the public feed through the built API container.
