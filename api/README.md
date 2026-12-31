# Register your API with NyxID

**English** · [简体中文](README.zh.md)

Agents can read your app's published configuration and their verified identity through NyxID. Register `GET /api/nyxid/openapi.json` to expose operations whose OpenAPI security allows public or signed proxy calls. The portal’s full HTTP reference, including browser-session operations, is at `GET /api/openapi.json`. When adding business operations, update the HTTP handler and OpenAPI definition in the same change. [HTTP routes](src/main.rs) · [OpenAPI definition](src/catalog.rs) · [Browser sign-in](oauth.md)

Enable [Agent tasks](../docs/reports.md) to publish organization report listing, submission and actions in both catalogs. The new action starts with no role or service account grants.

## Organization permissions

Organization deployments set the API’s `NYXID_ORG_ID` to the deployment owner on creation and update. When upgrading an existing app that uses an exact-scoped deployment key, refresh its scope against the current app with the updated template before the first automatic release. [Refresh the deployment key](../infra/chrono-cd/credentials.md) With browser sign-in configured, a current NyxID administrator of that organization can open **Account → Organization permissions** or visit `/en/admin`. The page shows the verified role, the roles allowed for each action, and whether each rule comes from code or MongoDB.

Define an action ID and its default roles in `src/permissions.rs`, include it in `ACTIONS`, and pass the verified organization and role to `permissions::allowed` in its handler. The editor stores overrides in the MongoDB `organizationPermissions` collection under the organization ID. Each business request reads the current policy. An empty role list denies the action to every role. Restoring the code default removes that override.

To restrict a proxy action to either of two groups and a required permission, set `proxyCondition` on the action to `{"groups":["reviewers","editors"],"permissions":["draft:read"]}`. The signed subject must have one of those groups and the exact permission. Browser and proxy calls both require an allowed organization role and access to the resource. The additional signed claims apply to proxy calls. To allow two complete paths, send `{"anyOf":[{"groups":["editors"],"permissions":["draft.write"]},{"groups":["on-call"],"permissions":["release.approve"]}]}`. An editor needs `draft.write` and an on-call caller needs `release.approve`. Values from different paths cannot be combined. To keep the condition when editing roles, omit `proxyCondition`. To remove it, send `null`.

The editor requests `GET /api/v1/admin/permissions/claim-options` when an administrator opens a claim selector. The API uses its existing confidential OAuth client and the administrator’s browser grant with the token introspection endpoint advertised by NyxID. It returns that account's roles, groups and permissions to the editor. The editor also lists saved values for the selected field from the current site policy. Business requests evaluate their own verified proxy claims locally. [Identity and Agent Keys](../docs/identity.md)

## Register the connection

Set `APP_URL` to the HTTPS origin in chrono-cd's deployment response, without the trailing slash. Choose a `SERVICE_SLUG`. Use `nyxid service list --output json` to check for an existing connection with that slug and endpoint. For an existing connection, use its ID with `nyxid service update "$SERVICE_ID" --openapi-spec-url "$APP_URL/api/nyxid/openapi.json"` after the new URL is deployed. This retains the connection ID and its grants. For a new organization connection, get its UUID from `nyxid org list --output json` and add `--org <organization UUID>` to the add command. [Deploy your app](../infra/chrono-cd/README.md)

```sh
nyxid service add --custom --slug "$SERVICE_SLUG" --label "$SERVICE_SLUG" \
  --endpoint-url "$APP_URL" --openapi-spec-url "$APP_URL/api/nyxid/openapi.json" \
  --auth-method none --output json
nyxid catalog endpoints "$SERVICE_SLUG" --output json
```

Save the creation response's `id` as `SERVICE_ID`. Discovery should include `GET /api/app`, `GET /api/v1/me` and the published discussion reads, posts and edits. Run `nyxid proxy request "$SERVICE_SLUG" api/app --via-service "$SERVICE_ID" --output json` to check the deployed name, layout and theme.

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

A deployment serving additional organization connections accepts their IDs in the comma-separated `NYXID_ADDITIONAL_SERVICE_IDS`. The primary `NYXID_SERVICE_ID` remains the account page's connection. Configure each extra connection with this site's JWT audience. For organization discussion management, enable delegation with scope `account:read` on the connection. The API verifies the signed subject, the delegated account's active status and the current organization role.

## Let people add the deployment to their own NyxID

Have the NyxID catalog publisher register the deployment’s HTTPS origin as the destination and JWT audience. Use JWT identity propagation, no upstream credential, no access-token forwarding, and the discovery URL `/api/nyxid/openapi.json`. Confirm the intended audience with the publisher. NyxID can automatically provision public credential-free services for every user who lists their connections. A private entry linked through `developer_app_ids` can be provisioned for users who have consented to the site’s OAuth client. [NyxID provisioning rules](https://github.com/ChronoAIProject/NyxID/blob/0b238d0052deb0d2bdeab3feb20985e195361df3/backend/src/services/unified_key_service.rs#L1840)

Set the API environment variables `NYXID_CATALOG_SLUG` and `NYXID_CATALOG_SERVICE_ID` to the published slug and canonical catalog ID. Keep the existing custom connection’s `NYXID_SERVICE_ID`. A catalog-only deployment can set it to the same catalog ID. After restart, `GET /api/app` exposes `agentService.catalogSlug` and a user signed in with hosted NyxID can start setup from Account. The API checks the current subject and personal connections before directing the browser to NyxID. Verify the entire path with an ordinary account. The user grants their own connection UUID to their key. Calling `/api/v1/me` through that connection should return the catalog ID in `serviceId`. The API checks the signature, audience and replay state for each trusted ID.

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
nyxid mcp discover --output json | jq --arg slug "$SERVICE_SLUG" --arg id "$SERVICE_ID" '.services[] | select(.service_slug == $slug and .service_id == $id) | .endpoints[] | {method, path}'
nyxid proxy request "$SERVICE_SLUG" api/v1/me --via-service "$SERVICE_ID" --output json
nyxid proxy request "$SERVICE_SLUG" 'api/v1/threads?space=public' --via-service "$SERVICE_ID" --output json
```

The public feed returns a `threads` array, which can be empty. Use the calling agent’s credential when checking MCP discovery. With a key authorized for this connection and its write operations, an external agent can create a private thread as its verified subject. Use the returned thread ID to reply or edit. Read its current visibility before supplying `expectedVisibility`. The example below creates a private thread and adds its first reply.

```bash
THREAD_ID=$(nyxid proxy request "$SERVICE_SLUG" api/v1/threads --via-service "$SERVICE_ID" \
  --method POST --header 'Content-Type:application/json' --data '{"ownerType":"personal","visibility":"private","title":"Draft","body":"First version"}' \
  --output json | jq -er '.thread.id') &&
nyxid proxy request "$SERVICE_SLUG" "api/v1/threads/$THREAD_ID/comments" --via-service "$SERVICE_ID" \
  --method POST --header 'Content-Type:application/json' --data '{"body":"First reply","expectedVisibility":"private"}' --output json
```

A direct request to a configured `/api/v1/me` returns 401. With all four identity environment variables unset it returns 503, while public pages and configuration remain available. [NyxID assertion claims](https://github.com/ChronoAIProject/NyxID/blob/34d0fed24694e82b33c22e73a63527e1b6b59d06/backend/src/services/identity_service.rs)

## Assertion recovery

Connect all API replicas to the same claim store. Each issuer, audience, service and assertion ID identifies one expiring key. A valid assertion is accepted after a durable acknowledgement. A restarted replica uses the same store immediately.

Set `EVENT_STORE_PROVIDER=redis` and supply `REDIS_URL` for Redis. Use a Redis 7.2+ primary with AOF enabled and `maxmemory-policy noeviction`. Configure `REDIS_AOF_REPLICAS` when replica disk acknowledgement is required and promote a replica containing acknowledged writes on failover. Set `EVENT_STORE_PROVIDER=mongo` to use the application’s MongoDB database, which stores one claim per document with majority journaled acknowledgement and a TTL index. The API checks the Redis AOF and memory policy at first use. All replicas must use the same Redis endpoint and logical database. MongoDB binds the selected provider for the application. The default provider is MongoDB. Applications may use Redis for other workloads without changing their assertion store.

New installations can deploy the keyed release directly. For an existing deployment still using the journal, including a direct upgrade that skipped the bridge release, deploy a bridge image first. The published bridge for this template is:

`ghcr.io/chronoaiproject/chrono-app-template-api@sha256:93089cfa8e8afc3e22481a2db08c71cf9a8a0d17bf7a9b9fa785c8df70ae6521`

A derived application must release its own bridge image with its own routes and replay namespaces. Use the dual-claim implementation from the bridge release, retain the same database and service settings, and record the digest that actually ran. Verify every API pod uses that digest and all retiring pods have exited. After this point keep the bridge running for at least 66 seconds, allowing additional time for measured clock skew, then roll out the keyed release. To return to a journal-based release, first deploy the same bridge digest, verify all pods, wait the same expiry window and then deploy the journal version. [Bridge source](https://github.com/ChronoAIProject/chrono-app-template/tree/f367311b6a06bff2a2b10965e0d9f19ec61610ff) · [Template pod and digest receipt](https://github.com/ChronoAIProject/chrono-app-template/actions/runs/48639952277/job/149491443088)

## Discussion spaces

Visitors use `/en/discussions`. The API checks each thread's stored owner and visibility for list, detail and comment access. A signed proxy identity can post, reply and edit with the permissions shown for the resource. Browser writes check the session and origin. Deletions require this browser session.

| Space | Who can read | Who can participate |
| --- | --- | --- |
| Public | Anyone, including anonymous visitors | Any signed-in person can comment, including people outside the publishing organization. |
| Personal | The owner can open their private threads. Everyone can read personal threads the owner publishes. | The owner manages their thread and its visibility. |
| Organization | Current organization admins, members and viewers can open internal threads. Published threads are public. | Members and admins can start and reply to internal threads. A member can edit or delete their own thread. Admins can manage and publish organization threads. |

An existing private or internal thread with comments cannot become public. To publish the topic while preserving earlier replies, create a new public thread. The original can also be published after all restricted comments have been deleted. Narrowing visibility applies to the thread and its replies together. The API checks visibility and permissions again on every change, including changes made through a stale browser tab.

The Assistant’s public read tools fetch without cookies. To use a private read or a write tool, connect a personal Assistant key belonging to the browser account on the official NyxID service. The browser sends `X-Chrono-Expected-Subject` to bind an authorized request to the account it observed. The API compares it with the current authenticated subject and checks the official discovery authority. A mismatch returns `409 account_changed`. For deletion, the portal asks the visitor to confirm the target and its audience. Thread edits, replies and Assistant deletions use `expectedVisibility` to detect audience changes. [How Assistant tools use identity](../docs/identity.md#let-the-assistant-use-the-portal)

The API stores a thread and its replies in one MongoDB document in `discussionThreads`. A write can check the parent audience and change its content atomically on standalone MongoDB. Each thread holds up to 1,000 comments of up to 2,000 Unicode code points each. On a new empty deployment, `GET /api/v1/threads?space=public` returns an empty list. The API verifies the signed proxy subject on each call. A signed organization subject can read its own internal threads. For writes that require an organization role, the API verifies the subject of a forwarded NyxID access token and checks current membership. Members can post internally and edit their own threads. Admins can publish for the organization. The service registration above keeps access-token forwarding disabled. Interactive writes use the browser session. [Browser OAuth setup](oauth.md) · [MongoDB provisioning](../infra/chrono-cd/README.md#mongodb)

From the `api/` directory run `cargo test --locked`. With local MongoDB and AOF-enabled Redis running, use `TEST_MONGODB_URI=mongodb://127.0.0.1:27018 TEST_REDIS_URL=redis://127.0.0.1:26379 cargo test --locked -- --ignored` for database acceptance. CI provisions both services and also reads the public feed through the built API container.
