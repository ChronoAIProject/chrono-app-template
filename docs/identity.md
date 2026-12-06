# Integrate NyxID identity

Use the browser route to sign in a person, the Assistant route to authorize text or voice tools, and the service route to verify an agent calling your API.

## Post using your Agent Key or Nyx Assistant

In **Account → Agent service access → Connect with a CLI assistant**, copy the prompt into your terminal assistant. It checks for the NyxID CLI, guides you through sign-in and connects the site using its published catalog entry or your existing shared connection. For a signed connection it verifies access with a read-only call to `/api/v1/me`. Without access to a shared connection, the prompt can add your own credential-free connection to the public API, including on a new HTTPS deployment. It verifies that connection against `/api/app` and checks operation discovery.

Sign in to the site, then choose **Account → Agent service access → Add to my NyxID**. If you already have one active personal connection, NyxID opens Agent Key setup with that connection selected. Multiple or disabled connections open the site’s connection list. For a first connection, review the site in NyxID and confirm or decline. After confirming, return to Account and select **Set up Agent Key** to grant proxy access. You can browse and sign in independently. A deployment with only a custom connection offers key setup to people who already have access.

After signing in to the site, select **Use services with Nyx Assistant** and review the permissions in NyxID. For a published catalog entry, the request includes this site, `llm-nyx` and `chrono-llm-public`. For a custom connection, select a personal key authorized for those three services. Service chat inherits the selected key's grants. Try “Create a private thread called Meeting notes on this site, then read its title back.” Text chat discovers and calls the site's operations through NyxID MCP with the same posting permissions as an external agent. Switch back to the page assistant to use voice and page tools.

## Sign in a browser user with OAuth

1. Register a confidential OAuth client for this deployment. Use the exact callback `/api/auth/nyxid/callback` on your app’s origin and keep the client secret and cookie encryption key on the API. If Account says sign-in is unavailable, open its setup guide. [Configure browser sign-in](../api/oauth.md)
2. Choose **Account → Sign in with NyxID** in the header. After a successful callback, **Account ID** shows the verified NyxID subject (`sub`). The OAuth client ID identifies the application.
3. Open **Discussions** and try replying to a public thread with that browser session. Guests can read public threads. [Discussion permissions](../api/README.md#discussion-spaces)

<details>
<summary>Browser sessions and discussion permissions</summary>

### Follow the session from callback to sign-out

The API exchanges the authorization code using PKCE S256, checks state and nonce, and verifies the ID token signature, issuer, audience and expiry. It takes the subject and optional display name from the verified claims, sets an encrypted HttpOnly session cookie and serves the profile through `GET /api/auth/nyxid/session`. The session lasts at most one hour and expires earlier if the ID token does.

The API keeps an encrypted OAuth access grant in MongoDB for organization lookups. It expires when the browser session or access token expires, whichever comes first. **Sign out** deletes the grant and clears this site's session. If grant deletion fails, sign-out returns 503 and can be retried after recovery. Rotating the cookie key invalidates existing browser sessions. [Browser OAuth setup and grant lifetime](../api/oauth.md)

### Check discussion access

Browser writes require a signed-in session on the app’s origin. An external agent can also use its NyxID connection to post, reply and edit under the same resource permissions. A private personal thread is visible to its owner. For internal organization threads, the API verifies the access-token subject and checks the current NyxID role. Viewers can read, members can start and reply to internal threads, and admins can also publish on behalf of the organization. An internal thread with restricted replies stays protected when an admin tries to publish it. [Discussion permissions](../api/README.md#discussion-spaces)

### Limit a proxy operation with a signed identity claim

Open `/en/permission-guide` to see how an administrator sets policy and how a personal or organization Key reaches the app. As an administrator of the deployment organization, open **Account → Organization permissions** and edit **Create an organization thread**. Select each required field. Within a field, a caller can match any selected value. For example, a rule can require membership in either of two review groups and a publishing permission. Every selected field must match.

Choose values from your NyxID account or from conditions already saved on this site. For a first-use value, copy its exact group, role or permission identifier from a source you can access in NyxID. The editor identifies an administrator-supplied value. Membership is checked against the signed caller when the Agent makes a request. A failed lookup can be retried, and previously saved values can still be kept or removed.

Review the browser and Agent summaries before saving. Both channels require the current organization role and resource access. Agent requests also require the selected signed claims. Reopen the action to check the saved values. Removing the additional conditions restores the role and resource checks alone.

</details>

## Which identity can perform an action?

A publishing or moderation bot needs a service connection and a business permission. For a personal Key the signed subject identifies the account. For an ordinary organization-owned Key it identifies the organization that owns the Key. The person who approved the Key can have different permissions.

| Concept | Owner | Where it takes effect |
| --- | --- | --- |
| Key owner, allowed services and operation scope | NyxID | The gateway decides whether this Key can reach the site |
| The subject’s org role (`admin/member/viewer`) | NyxID | The site looks up the subject in the target org and compares the role to its own rule |
| Global roles, groups and permissions | NyxID | Signed subject claims available for Agent checks |
| Business actions, allowed org roles and additional Agent requirements | This site | The administrator saves per-action rules on the site |
| Ownership, visibility, revisions and proof status | This site's business logic | Determines whether this request can act on this resource |

**Permission relationships**

```text
Personal Key -> account ----+
Org Key ------> owning org -+-> subject (sub)
                                |
                                +-> memberships -> groups[]
                                |                  |
                                |                  +-> group-granted roles --+
                                +-> directly assigned roles -----------------+
                                                                            |
                                                          resolved roles[] -+
                                                                 |
                                                                 v
                                                            permissions[]

Target organization + subject -> current organization role
Action + organization         -> saved policy or code default
Resource + requested change   -> ownership, visibility or revision
```

**Request architecture**

```text
Browser -> NyxID login -> browser session -----------------------+
                                                                 |
Agent -> NyxID checks Key, service and applicable operation      |
           |                                                     |
           +-> signed subject, service and RBAC claims ----------+-> App
           +-> delegation or supported forwarded access token ---+    |
                                                                      v
                  current org role -> action policy -> resource checks
                                         |
                        for Agent: one complete claim path must match
```

The site checks the current role for the target organization. NyxID's organization authorization lookup reports direct ownership of the same organization as `admin`. An organization Key used on another organization's service must qualify for that target organization. A connection that injects a delegation token refuses Keys carrying operation scopes at the gateway. An app-side role setting can only apply to requests the gateway delivers. The normal signed assertion carries the subject and service. Its `jti` identifies this assertion. The site uses these inputs to decide each request. [NyxID delegation limits](https://github.com/ChronoAIProject/NyxID/blob/1a692583259ae572fa1c88edba532747dd27fffc/docs/AGENT_OPERATION_SCOPES.md#L129) · [Organization authorization](https://github.com/ChronoAIProject/NyxID/blob/1a692583259ae572fa1c88edba532747dd27fffc/backend/src/handlers/orgs.rs#L775)

**Use cases for organization automation**

```text
Public indexer     -> read published material             -> public route
Discussion bot     -> create internal thread              -> create-thread rule
Moderator          -> delete another person's org comment -> browser role, Agent Key role or service account grant
Organization bot   -> use service as the owning org       -> check org's own claims
Deployment runner  -> update service images               -> chrono-cd service grant
```

### Which organization controls site permissions?

An organization deployment sets `NYXID_ORG_ID` to the organization that manages the site. The permissions page shows this ID and the signed-in user's current role in that organization. The site stores the action policy under the organization ID. NyxID maintains the user's memberships. A user who is a viewer in the site's organization and an administrator in another organization has the viewer role here.

Discuss uses `GET /api/v1/orgs` to show a signed-in user's organization spaces. An organization thread stores the owner's organization ID. Reading an internal thread checks membership in its owning organization. Managing the site's action policy checks the user's admin role in the deployment organization through `GET /api/v1/orgs/{id}/authorization`.

A service account has an owner. Adding an individual account to an action checks its NyxID management record against the deployment organization. In organization mode the site checks the exact action scope and the verified service account subject. It reads the optional `organization_id` from that subject’s UserInfo response on the trusted provider origin and requires it to equal `NYXID_ORG_ID`. A missing or different organization ID denies the action. For example, an account in another organization can obtain the same scope and still receives HTTP 403.

### Organization Key or Service Account?

Choose the owner and the machine identity in **NyxID → Organizations → Service Accounts** when a CI job or monitor needs its own credentials. An organization administrator can create a General Service Account under that organization. Assigning roles to it requires a NyxID platform administrator. The owning organization manages the account and its credentials. The site's permission editor manages actions and resource access.

```text
Ordinary organization Key          Organization-owned General Service Account
  owner_id = org ID                  owner_user_id = org ID
       |                             id = service account ID
       v                                   |
  NyxID checks Key scope             client_id + client_secret
       |                                   v
       |                             client_credentials -> access token
       |                                   |
       v                                   v
  signed sub = org ID                signed sub = service account ID
  org roles, groups, permissions     direct roles -> permissions, groups = []
       |                                   |
       +------------> proxy route checks the subject’s current role in the target org
```

For an ordinary Key, the organization is the subject. For a General Service Account, the organization owns the credential record and NyxID signs the service account's own ID. It can obtain a token with a subset of its allowed OAuth scopes. Proxy access needs the `proxy` scope or its supported alias and an accessible service connection resolved for the effective owner. In a signed assertion, `roles[]` and `permissions[]` come from roles assigned directly to the Service Account. A path requiring membership in `groups[]` cannot match its empty groups array. For proxy calls, the app checks the required organization role for the signed subject. [NyxID Service Accounts](https://github.com/ChronoAIProject/NyxID/blob/1a692583259ae572fa1c88edba532747dd27fffc/docs/SERVICE_ACCOUNTS.md) · [Role assignment](https://github.com/ChronoAIProject/NyxID/blob/1a692583259ae572fa1c88edba532747dd27fffc/backend/src/handlers/admin_service_accounts.rs#L314) · [Signed identity](https://github.com/ChronoAIProject/NyxID/blob/1a692583259ae572fa1c88edba532747dd27fffc/backend/src/services/identity_service.rs#L64)

The NyxID management response exposes the record's effective `owner_id`, Service Account `id`, public `client_id`, configured `allowed_scopes`, `role_ids` and active status. On the app, `/api/v1/me` returns only `subject` and `serviceId`. In this flow the management record supplies the owner ID and the signed `sub` identifies the caller. [Management response](https://github.com/ChronoAIProject/NyxID/blob/1a692583259ae572fa1c88edba532747dd27fffc/backend/src/handlers/admin_service_accounts.rs#L235)

For monitoring and CI, `proxy` (or `proxy:*`) allows the ordinary proxy scope check. `llm:proxy` covers the LLM gateway. `roles` and `groups` select fields in OAuth userinfo. `user-services:read` can expose nonsecret connection metadata with the corresponding connection grant. Catalog skill reads and writes require the dedicated catalog authority defined by NyxID. Site business actions still use this site's authorization policy. [NyxID scope reference](https://github.com/ChronoAIProject/NyxID/blob/1a692583259ae572fa1c88edba532747dd27fffc/docs/SERVICE_ACCOUNTS.md#L489)

| Scenario | Identity and result |
| --- | --- |
| Monitor a connection | An authorized Service Account can call `GET /api/v1/me` to check its own subject and service. A public health check can use the public health endpoint. |
| Give each CI job its own credentials | Each Service Account has its own ID and secret. The organization can disable one account or rotate its secret. Rotation revokes the issued tokens for that account. |
| Read protected drafts | In an isolated Lean4Human deployment with delegation enabled, the ordinary organization Key read drafts (200). The General Service Account reached `/api/v1/me` (200, Service Account ID) and received `401 organization_sign_in_required` on the same draft read. This historical deployment exercised the proxy route. |

### Configure a business action

The organization permissions editor stores browser roles, personal Agent Key proxy roles, and service account access for each registered action. New actions start with empty access lists. The existing organization discussion rules preserve their previous browser and proxy access. Each saved change increments the shared policy revision. On this template, `discussion.create-thread` lets an authorized service account create internal discussions for the deployment organization. `discussion.moderate-comments` lets an authorized account delete comments on that organization’s discussions.

The scope uses `<permissionNamespace>:<action-id>`. Keep the `permissionNamespace` in `app.config.json` stable across deployments. Changing the displayed site name leaves scopes intact. The template uses `chrono-studio`.

For a scheduled job or CI worker, create a **General Service Account** under the organization that owns the deployment. Its `owner_id` identifies the organization. Its `id` identifies the worker and is the `sub` in its access token. As an organization administrator, open **Organization permissions**, choose the action and its service account access. Choose selected accounts to grant access to specific IDs. An empty selection denies all service accounts. Choose all accounts to include every active service account in the deployment organization with this action’s scope, including future accounts. The site verifies organization ownership. Switching back to selected accounts uses the saved IDs. Copy the action’s **Required access token scope** to the account’s allowed scopes in NyxID.

The worker uses its separate `client_id` and `client_secret` to call NyxID. Supply these as `NYXID_CLIENT_ID` and `NYXID_CLIENT_SECRET` from the worker’s secret store. Set `NYXID_ISSUER` to the trusted NyxID HTTPS origin configured for the deployment, `ACTION_SCOPE` to the displayed scope, and `ACTION_URL` to the action’s HTTPS URL on the application. The example calls a registered JSON POST operation. Prepare its documented body as `request.json` and include any headers required by that operation.

```sh
set -eu
access_token=$(
  printf '%s' "$NYXID_CLIENT_SECRET" |
    curl --fail --silent --show-error --proto '=https' \
      --data 'grant_type=client_credentials' \
      --data-urlencode "client_id=$NYXID_CLIENT_ID" \
      --data-urlencode 'client_secret@-' \
      --data-urlencode "scope=$ACTION_SCOPE" "$NYXID_ISSUER/oauth/token" |
    jq -er '.access_token | strings | select(length > 0)'
)
test -n "$access_token"
printf 'Authorization: Bearer %s\n' "$access_token" |
  curl --fail --silent --show-error --proto '=https' \
    --header @- --json @request.json "$ACTION_URL"
```

NyxID issues the short-lived access token. The worker sends this Bearer token directly to the application. The site verifies the token and requires its issuer and audience to match the trusted OIDC issuer, checks the service account’s live identity and applies the action’s selected-account or organization-wide rule. If the rule requires roles or permissions, include the NyxID `roles` scope so UserInfo can return their current values. A General Service Account has an empty group list. In selected-account mode, remove its ID from the action, save, and repeat the request with the same still-valid token. The site refuses the next call with HTTP 403. [NyxID client credentials](https://github.com/ChronoAIProject/NyxID/blob/898fdf245d7d5b1f0bfb3ae9a00f2e659579133e/docs/SERVICE_ACCOUNTS.md#L173-L207)

#### Manage one grant through the organization connection

Use the site's existing NyxID organization service connection. Its `id` selects the connection, including a custom connection. Enable signed JWT identity and the `account:read` delegation on the connection, then grant a personal administrator’s Agent Key access to it in NyxID. The site verifies the assertion’s issuer, audience, trusted connection ID and one-time ID. It checks that the signed delegation names the same subject and carries `account:read`, then looks up the person’s current organization membership.

Open **Organization permissions**, edit the action, enter the service account’s **NyxID service account ID** under **Service accounts eligible for this action** and save. The site checks that the account is active and belongs to this organization. **Service accounts allowed for this action** shows the current grant. The browser policy API uses `verifiedServiceAccountSubjects` for candidate registration. The service account uses its own OAuth access token when it runs the business action.

Set `NYXID_API_ORIGIN` to the NyxID proxy origin, `CONNECTION_SLUG` and `CONNECTION_ID` to the existing connection’s slug and ID, `ACTION_ID` to the registered action, and `ACCOUNT_ID` to the service account ID. Provide the administrator’s personal Key as `NYXID_AGENT_KEY` from secret storage. Set `ALLOWED` to `true` to grant or restore access and `false` to revoke it.

```sh
set -eu
url="$NYXID_API_ORIGIN/api/v1/proxy/s/$CONNECTION_SLUG/api/v1/admin/permissions/actions/$ACTION_ID/service-accounts/$ACCOUNT_ID?_nyxid_via=$CONNECTION_ID"
proxy() {
  printf 'Authorization: Bearer %s\n' "$NYXID_AGENT_KEY" |
    curl --fail --silent --show-error --proto '=https' --header @- "$@" "$url"
}
current=$(proxy)
revision=$(printf '%s\n' "$current" | jq -er '.revision')
body=$(jq -nc --argjson revision "$revision" --argjson allowed "$ALLOWED" '{revision:$revision,allowed:$allowed}')
proxy --request PUT --json "$body"
```

In selected mode, GET and PUT return the policy revision and whether the account has an individual grant. If the revision is stale, read the current grant before retrying. In organization mode, both operations return HTTP 409 with `organization_service_account_mode`. Change the action to selected mode in the editor to manage individual grants.

**Choosing a condition.** A single path is sufficient when an action requires group A or B and the same permission for both. Use two alternative paths when the roles that grant permissions are assigned independently of the groups. For instance, select `editors` with `draft.write` in the first path and `on-call` with `release.approve` in the second. Each field within a path must match. Any selected value of that field suffices. A caller in `editors` with only `release.approve` matches neither path. An empty condition leaves the role and resource checks in force. The browser uses its own session and the allowed organization roles.

NyxID derives permissions from directly assigned roles and roles inherited through groups. If every member of a group already inherits a permission through that group, membership implies the permission. The signature contains all resolved permissions together. It does not identify which role contributed each one. Two jobs using the same subject and identical claims receive the same app decision for the same action and resource. Administrators can inspect account candidates or reuse saved identifiers. A manually supplied identifier becomes effective when a caller presents the matching signed value. [NyxID's RBAC resolver](https://github.com/ChronoAIProject/NyxID/blob/1a692583259ae572fa1c88edba532747dd27fffc/backend/src/services/rbac_helpers.rs#L54)


## Connect Nyx Assistant for text or voice

On a deployment with Nyx Assistant enabled, open the panel and choose **Connect**. In NyxID, check the authorization code, the key owner and the services. The widget preselects a dedicated key. **Text only** requests `proxy` access to `llm-nyx` and `chrono-llm-public`. **Text and voice calls** also requests `llm-openai`. The SDK verifies the approved services and receives a separately revocable child credential. The parent secret stays in NyxID.

- **Signed out · Assistant disconnected**

  Browse public threads. Open Account to sign in and reply, or connect Assistant to look up public information.
- **Signed in · Assistant disconnected**

  Check your Account ID and reply to public threads in Discussions. Connect Assistant to start a text chat or authorize voice.
- **Signed out · Assistant connected**

  Ask Assistant to open the studio or find public threads. To read your private threads through Assistant, sign in with the account that owns your personal key.
- **Signed in · Assistant connected**

  Ask Assistant to find public content. To use private discussion tools or post replies through Assistant, check that your verified personal key belongs to the signed-in account on the official NyxID service. Internal organization threads also require the appropriate current role.

Type a message to try text chat. With an authorized voice connection, empty the composer, select **Voice call** and grant microphone access. Dialling requests the browser’s default microphone immediately and starts a new WebRTC session through the OpenAI connection. If the browser finds no input, the widget returns to the composer. Connect a microphone to try again. Clearing **Enable voice calls** ends the current call and hides the call button. The browser remembers that setting for the site. Reloading ends a live call.

<details>
<summary>Assistant credential lifetime, page tools and identity binding</summary>

### Refresh, switch accounts or disconnect

On supported browsers, the SDK encrypts its child credential with AES-GCM in local storage and keeps its non-exportable key in IndexedDB on this origin. It verifies the credential with NyxID before restoring it. If secure storage is unavailable, the SDK uses page memory. Tab-local session storage holds the panel state, draft and recent text conversation. After verifying the grant, the SDK restores records for the current tab, portal account (or guest) and verified Assistant grant. A different account or key opens a separate conversation. A pending authorization can resume in its original tab before it expires. [SDK session storage](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/919e98cbe38bfa83a87e306e597743c5c0c362e8/src/widget-session.ts)

After browser sign-out or an account switch, the Assistant connection still belongs to the original key. Reconnect if the child credential expires. **Disconnect** revokes the child credential issued for this connection. The parent key and other children have their own lifetimes. To use a different key, disconnect first and then reconnect. If revocation fails, check the child credential in NyxID. [SDK authorization and revocation](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/919e98cbe38bfa83a87e306e597743c5c0c362e8/src/widget-auth.ts) · [NyxID child credential lifecycle](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/auth_agent_key_login_service.rs)

### Let the assistant use the portal

Text chat and temporary voice calls use the same portal tools. The model serving the request receives the tool descriptions and the results of tools it invokes, including any private discussion content returned by an authorized read.

| Ask the assistant to… | What the portal does |
| --- | --- |
| “Open the identity guide in Chinese” | Opens a portal page, reads the identity guide or returns a resource link. The language list comes from the portal registry. |
| “Preview the Gallery layout on mobile” | Changes the studio draft and viewport. Reset restores the deployed defaults. Export downloads the configuration for the developer to adopt. |
| “Which account am I using?” | Checks sign-in status. A matching personal key can read the account details or sign out. For sign-in, Assistant opens Account so the visitor can continue at NyxID. |
| “Show the latest public threads” | Opens a discussion space or thread and reads public threads and replies anonymously, with pagination. Listing personal and organization spaces uses the portal account. |
| “Reply to this thread” | Submits the requested reply to the discussion API. For deletions, the portal asks the visitor to confirm the target and audience. |

For private reads and all Assistant discussion writes, the tools require a verified personal key from the official NyxID service and a matching signed-in browser subject. The API checks the current session against `X-Chrono-Expected-Subject` and checks the current role for organization data. Comment creation and edits, thread edits and Assistant deletions use `expectedVisibility` to detect audience changes. If another tab switches the account or authorization changes, reopen the discussion with the matching account and key. [Discussion permissions](../api/README.md#discussion-spaces) · [Studio configuration](../README.md#choose-a-layout-and-palette)

### Bind identity for another protected tool

1. Verify the browser session server-side. Identify the user by the trusted issuer and `sub`. Verify the Agent Key with NyxID and read the SDK’s `ownerType` and `ownerId` (NyxID fields `owner_type` and `owner_id`), `keyId` for the parent Agent Key and `credentialId` for its child. Check expiry and effective services. Older responses can omit `ownerType`. A binding that requires a typed owner must wait for a verified type. Display names and email addresses are presentation fields. [SDK identity fields](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/919e98cbe38bfa83a87e306e597743c5c0c362e8/src/agent-identity.ts)
2. For personal binding, require a `personal` owner whose ID equals the verified browser subject in the same NyxID installation. When registering widget tools, read the SDK-verified `widget.access?.ownerType` and `widget.access?.ownerId`. The widget supports `data-owner-id` for a personal binding and `data-catalog-services` for required catalog identities. Configure the expected identity before connecting and re-create the widget on account or workspace switches. The backend must independently authorize protected operations.
3. For an organization-owned key, verify the organization ID and the user’s current membership and role for the requested resource. The person who approved a key, the organization that owns it and the person using the browser can be different principals. Check service and operation scope as well as access to that resource. Deny access when identity, membership or scope cannot be verified.
4. Exercise mismatched personal accounts, an organization member with insufficient permissions, a revoked child, an expired browser session and an account change in another tab. A failed binding must leave the protected action unavailable. Show the person which account or connection to change and which access will be revoked when they disconnect. [Agent Key login in NyxID](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/auth_agent_key_login_service.rs)

</details>

## Register your API for agent calls

1. Open **OpenAPI specification** on the portal, or request `GET /api/openapi.json` on your deployment. The public catalog lists the app configuration operation (`getAppConfig`), discoverable discussion operations and the protected caller identity operation (`getMyIdentity`).
2. Register the deployment’s HTTPS origin and its agent-facing `/api/nyxid/openapi.json` URL as a NyxID custom service. Set `SERVICE_SLUG` to its slug and `SERVICE_ID` to the returned connection ID. Run `nyxid catalog endpoints "$SERVICE_SLUG" --output json` to check discovery. Enable signed identity propagation on the connection and configure the API with the issuer, JWKS URL, audience and service connection ID. [Register and configure the connection](../api/README.md)
3. Once the API is ready, use a NyxID CLI session authorized for the connection to invoke `GET /api/v1/me` through the proxy.

   ```sh
   nyxid proxy request "$SERVICE_SLUG" api/v1/me --via-service "$SERVICE_ID" --output json
   ```

   In a successful response, check that `subject` identifies the caller and `serviceId` matches `SERVICE_ID`. A direct browser request without a proxy assertion returns 401 when identity verification is configured. With verification disabled, the endpoint returns 503.

<details>
<summary>Proxy assertions and deployment credentials</summary>

NyxID injects a fresh `X-NyxID-Identity-Token` on each proxy call. The API checks the RS256 signature, issuer, audience, service ID and lifetime, which is capped at 60 seconds. ReplayGuard claims the one-use token ID in the shared event stream before the API accepts it. [NyxID identity signer](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/identity_service.rs) · [ReplayGuard persistence and recovery](architecture.md)

A person or organization owns the chrono-cd application. GitHub Actions uses a separate expiring Agent Key, stored as `CHRONO_CD_API_KEY` in the GitHub `production` environment. Its scope lets Actions read one app and its status and update its images. Refresh the scope from the live spec after first creation and after spec changes. To rotate, replace the secret with a new scoped key, verify a deployment and revoke the old key. The OAuth client ID, Assistant Agent Key ID, service connection ID and deployment owner ID each identify a different object. [Deploy your app](../infra/chrono-cd/README.md) · [Scope and rotate the deployment key](../infra/chrono-cd/credentials.md)

</details>

[简体中文](identity.zh.md) · [Template quick start](../README.md)
