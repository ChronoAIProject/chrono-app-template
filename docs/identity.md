# Who is acting in a Nyx app?

Open **Account** to see who signed in to this app. Open **Nyx Assistant** to authorize a key for chat. A visitor can do either first. The website verifies the browser user through OpenID Connect. The Assistant SDK asks NyxID to verify the owner and service permissions of the Agent Key approved for this page. [Browser sign-in setup](../api/oauth.md) · [Assistant SDK](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/e2717685e41b39fef7704f1683b05dd6da24dbb2/README.md)

## Four states you can try

| Browser session | Assistant connection | What the visitor can do |
| --- | --- | --- |
| Signed out | Disconnected | Browse the public app, sign in to the site, or start Assistant authorization. |
| Signed in | Disconnected | See the verified account ID in Account and reply to public discussions. Chat still asks the visitor to authorize an Agent Key. |
| Signed out | Connected | Chat using the approved key’s services. Account still offers browser sign-in. |
| Signed in | Connected | Use both features. The browser subject and key owner can belong to different people, or the key can belong to an organization. |

**Sign out** removes this session’s stored organization lookup grant and clears the app’s browser cookies. **Disconnect** in Assistant revokes the delivered child credential at NyxID. Its parent Agent Key and sibling credentials retain their own lifetimes. Switching the signed-in website user leaves an existing Assistant authorization attached to its original key. Disconnect that key explicitly to revoke the child before connecting a different one. If a revocation request fails, check the credential in NyxID before treating access as revoked. [SDK authorization and revocation](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/e2717685e41b39fef7704f1683b05dd6da24dbb2/src/widget-auth.ts) · [NyxID child credential lifecycle](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/auth_agent_key_login_service.rs)

## Follow a browser sign-in

1. The app owner registers a confidential OAuth client for this deployment and its exact callback, `/api/auth/nyxid/callback`. Its client ID identifies the application. The API keeps the client secret and cookie encryption key server-side.
2. The visitor signs in on NyxID. The API exchanges the authorization code using PKCE S256, checks the flow state and nonce, and verifies the ID token signature, issuer, audience and expiry. It takes the subject and display name from the verified claims.
3. The API sets an encrypted HttpOnly session cookie. The browser reads the profile through `GET /api/auth/nyxid/session`. The session expires within one hour or at the token’s earlier expiry. Logging out clears the local session. [Configure and test browser sign-in](../api/oauth.md)

## Who can open a discussion?

Anyone can read a public thread. Posting a reply requires a signed-in browser on the app’s origin. A personal thread can stay private to its owner. For an organization’s internal thread, the API verifies the token subject and checks the visitor’s current role with NyxID. Viewers can read, members can start and reply to internal threads, and admins can also publish for the organization. Earlier internal replies stay protected when the admin tries to publish the thread. [Discussion permissions](../api/README.md#discussion-spaces)

## Follow an Assistant connection

The widget is enabled by default. Set `NYX_ASSISTANT_ENABLED=false` on the API to disable it. When the visitor selects **Connect**, NyxID presents an authorization request. The visitor checks the code and chooses or creates the parent Agent Key in NyxID. The SDK receives a separately revocable child credential, verifies the grant with NyxID, and uses it through the SDK relay. The parent’s secret stays with NyxID.

The widget sends `key_source=new` to preselect a dedicated key. It requests the `proxy` permission with `llm-nyx` and `chrono-llm-public` for text chat. On return, the SDK requires `proxy`, also accepts `read`, and rejects other scopes. It checks that the granted connections are active and match exactly those services, with no unrestricted service access or node access. It sets `data-voice="false"`. The deployed app’s own service connection requires a separate grant before an agent can call it. A connected chat widget alone gives the app no evidence of its visitor’s identity or organizational role. [Widget defaults](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/e2717685e41b39fef7704f1683b05dd6da24dbb2/src/widget.ts) · [Grant verification](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/e2717685e41b39fef7704f1683b05dd6da24dbb2/src/widget-auth.ts)

With `data-storage="memory"`, the granted child credential lives in the current page’s memory. Reloading discards this local copy. An **unfinished authorization request** can be kept in tab-local session storage so the visitor can resume it before it expires. Refreshing and explicitly revoking the child have different effects on NyxID’s server-side credential. [SDK storage and pending requests](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/e2717685e41b39fef7704f1683b05dd6da24dbb2/src/widget-auth.ts)

## Follow an agent call into the app

The app owner registers the deployment’s HTTPS origin and `/api/openapi.json` with NyxID, enables signed identity propagation, and configures the API with its issuer, JWKS URL, audience and service connection ID. An authorized agent invokes `GET /api/v1/me` through this connection. NyxID injects a fresh `X-NyxID-Identity-Token` for that call. The API verifies the signature, destination, lifetime and one-use token ID in the running process, then returns `subject` and `serviceId`. Use this path to test the registered connection. A direct browser request to a configured endpoint returns 401. A fresh app with identity verification disabled returns 503. [Register the service and test a proxy call](../api/README.md) · [NyxID identity signer](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/identity_service.rs)

A deployment has another owner. A person or organization owns the chrono-cd application. GitHub Actions uses a scoped credential to update its images. Keep this credential in the GitHub deployment environment. The OAuth client ID, Agent Key ID, service connection ID and deployment owner each identify a different object. [Deploy your app](../infra/chrono-cd/README.md) · [Scope the deployment key](../infra/chrono-cd/credentials.md)

## When a product needs a linked identity

The starter runs browser sign-in and Assistant independently. If a feature will read private resources or perform actions for the signed-in user, define its binding before enabling that feature.

1. Verify the browser session server-side. Identify the user by the trusted issuer and `sub`. Verify the Agent Key with NyxID and read the SDK’s `ownerType` and `ownerId` (NyxID fields `owner_type` and `owner_id`), `keyId` for the parent Agent Key and `credentialId` for its child. Check expiry and effective services. Older responses can omit `ownerType`. A binding that requires a typed owner must wait for a verified type. Display names and email addresses are presentation fields. [SDK identity fields](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/e2717685e41b39fef7704f1683b05dd6da24dbb2/src/agent-identity.ts)
2. For personal binding, require a `personal` owner whose ID equals the verified browser subject in the same NyxID installation. The widget supports `data-owner-id` for a personal binding and `data-catalog-services` for required catalog identities. Configure the expected identity before connecting and re-create the widget on account or workspace switches. The backend must independently authorize protected operations.
3. For an organization-owned key, verify the organization ID and the user’s current membership and role for the requested resource. A person who approved a key, the organization that owns it and the person using the browser can be different principals. Check service and operation scope as well as access to that resource. Deny access when identity, membership or scope cannot be verified.
4. Exercise mismatched personal accounts, an organization member with insufficient permissions, a revoked child, an expired browser session and an account change in another tab. A failed binding must leave the protected action unavailable. Show the person which account or connection to change and which access will be revoked when they disconnect. [Agent Key login in NyxID](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/auth_agent_key_login_service.rs)

[简体中文](identity.zh.md) · [Template quick start](../README.md)
