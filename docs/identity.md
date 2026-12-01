# Website sign-in and Assistant access

Open Account and sign in with NyxID to reply to a discussion. On sites with Nyx Assistant enabled, open the assistant, choose **Connect** and authorize an Agent Key to get help finding information. You can use either feature on its own.

## What can I do with my current access?

- **Signed out · Assistant disconnected**

  Browse public threads. Open Account to sign in and reply, or connect Assistant to look up public information.
- **Signed in · Assistant disconnected**

  Check your verified account ID in Account and reply to public threads. Open Assistant and authorize a key to start a chat or voice call.
- **Signed out · Assistant connected**

  Ask Assistant to open the studio or find public threads. To read your private threads through Assistant, sign in with the account that owns your personal key.
- **Signed in · Assistant connected**

  Ask Assistant to find public content. To read private threads or post replies on your behalf, use a personal key owned by the signed-in account. Organization threads also require the appropriate role.

## Switch accounts or disconnect Assistant

Signing out in Account clears this site's session and removes its grant for organization lookups. If you sign in with another account, the Assistant connection still belongs to the original key.

Choosing **Disconnect** in Nyx Assistant revokes the child credential issued for this connection. The parent key and its other children have their own lifetimes. To use a different key, disconnect first and then reconnect. If revocation fails, check the child credential in NyxID. [SDK authorization and revocation](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/919e98cbe38bfa83a87e306e597743c5c0c362e8/src/widget-auth.ts) · [NyxID child credential lifecycle](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/auth_agent_key_login_service.rs)

## Developer reference

<details>
<summary>Browser sign-in and discussion permissions</summary>

### Follow a browser sign-in

If Account says sign-in is unavailable, the app owner can open the setup guide from that page.

1. The app owner registers a confidential OAuth client for this deployment and its exact callback, `/api/auth/nyxid/callback`. Its client ID identifies the application. The API keeps the client secret and cookie encryption key server-side.
2. The visitor signs in on NyxID. The API exchanges the authorization code using PKCE S256, checks the flow state and nonce, and verifies the ID token signature, issuer, audience and expiry. It takes the subject and display name from the verified claims.
3. The API sets an encrypted HttpOnly session cookie. The browser reads the profile through `GET /api/auth/nyxid/session`. The session expires within one hour or at the token’s earlier expiry. Logging out clears the local session. [Configure and test browser sign-in](../api/oauth.md)

### Who can open a discussion?

Anyone can read a public thread. Posting a reply requires a signed-in browser on the app’s origin. A personal thread can stay private to its owner. For an organization’s internal thread, the API verifies the token subject and checks the visitor’s current role with NyxID. Viewers can read, members can start and reply to internal threads, and admins can also publish for the organization. Earlier internal replies stay protected when the admin tries to publish the thread. [Discussion permissions](../api/README.md#discussion-spaces)

</details>

<details>
<summary>Assistant authorization, voice and page tools</summary>

### Follow an Assistant connection

Open **Nyx Assistant** and select **Connect**. In NyxID, check the authorization code, the key owner and the service list. The widget preselects a dedicated key. Choosing **Text only** requests `proxy` access to `llm-nyx` and `chrono-llm-public` for chat. **Text and voice calls** also requests `llm-openai`. The SDK verifies the approved services and receives a separately revocable child credential. The parent secret stays in NyxID. [Browser sign-in setup](../api/oauth.md)

**Text and voice.** Typing sends a text request. With an empty composer, select the call button to start a new WebRTC voice session using the authorized OpenAI connection. Dialling requests the browser’s default microphone immediately. If the browser finds no input, the widget returns to the composer. Connect a microphone to call again. Clearing **Enable voice calls** in the panel ends the current call and hides the call button. The browser remembers this choice for the site. Each call starts a new session. Reloading the page ends a live call. The portal shares tool descriptions and the invoked tools’ results with the model serving text or voice. Reading a private discussion through a tool sends the returned discussion content to that model.

**What survives a refresh.** On supported browsers, the SDK encrypts its child credential with AES-GCM in local storage and keeps its non-exportable key in IndexedDB on this origin. It verifies the credential with NyxID before restoring it. If secure storage is unavailable, the SDK uses the current page’s memory. The SDK uses tab-local session storage for the panel state, draft and recent text conversation. After verifying the grant, it restores the records scoped to the browser tab, the portal account (or guest) and the verified Assistant grant. A different account or key opens a separate conversation. A pending authorization can also resume in its original tab before it expires. **Disconnect** revokes the Assistant child credential. [SDK session storage](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/919e98cbe38bfa83a87e306e597743c5c0c362e8/src/widget-session.ts)

### Let the assistant use the portal

The portal registers its page tools for text chat and temporary voice calls. A tool can return data to the model or change the current page.

| Ask the assistant to… | What the portal does |
| --- | --- |
| “Open the identity guide in Chinese” | Opens a portal page, reads the identity guide or returns a resource link. The language list comes from the portal registry. |
| “Preview the Gallery layout on mobile” | Changes the studio draft and viewport. Reset restores the deployed defaults. Export downloads the configuration for the developer to adopt. |
| “Which account am I using?” | Checks sign-in status. A matching personal key can read the account details or sign out. For sign-in, the assistant opens Account so the visitor can continue at NyxID. |
| “Show the latest public threads” | Opens a discussion space or thread and reads public threads and replies anonymously, with pagination. Listing personal and organization spaces uses the portal account. |
| “Reply to this thread” | Submits the requested reply to the discussion API. When deleting a thread or reply, the portal asks the visitor to confirm the target and audience. |

Private discussion reads and discussion writes require a verified personal Assistant key from the official NyxID service whose owner matches the current browser subject. The API checks the session when executing the request. For organization data, it checks the current role. For replies, it checks that the audience still matches the one the visitor saw. If another tab switches the account or authorization changes, reopen the discussion with the matching account and key. [Discussion permissions](../api/README.md#discussion-spaces) · [Studio configuration](../README.md#choose-a-layout-and-palette)

</details>

<details>
<summary>Service calls, identity binding and deployment credentials</summary>

### Follow an agent call into the app

The app owner registers the deployment’s HTTPS origin and `/api/openapi.json` with NyxID, enables signed identity propagation, and configures the API with its issuer, JWKS URL, audience and service connection ID. An authorized agent invokes `GET /api/v1/me` through this connection. NyxID injects a fresh `X-NyxID-Identity-Token` for that call. The API verifies the signature, destination, lifetime and one-use token ID in the shared event stream, then returns `subject` and `serviceId`. Use this path to test the registered connection. A direct browser request to a configured endpoint returns 401. A fresh app with identity verification disabled returns 503. [Register the service and test a proxy call](../api/README.md) · [NyxID identity signer](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/identity_service.rs)

A deployment has another owner. A person or organization owns the chrono-cd application. GitHub Actions uses a scoped credential to update its images. Keep this credential in the GitHub deployment environment. The OAuth client ID, Agent Key ID, service connection ID and deployment owner each identify a different object. [Deploy your app](../infra/chrono-cd/README.md) · [Scope the deployment key](../infra/chrono-cd/credentials.md)

### When a product needs a linked identity

The starter binds private page tools to the matching browser user. When adding another protected tool, identify which user, key and permission its operation requires.

1. Verify the browser session server-side. Identify the user by the trusted issuer and `sub`. Verify the Agent Key with NyxID and read the SDK’s `ownerType` and `ownerId` (NyxID fields `owner_type` and `owner_id`), `keyId` for the parent Agent Key and `credentialId` for its child. Check expiry and effective services. Older responses can omit `ownerType`. A binding that requires a typed owner must wait for a verified type. Display names and email addresses are presentation fields. [SDK identity fields](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/919e98cbe38bfa83a87e306e597743c5c0c362e8/src/agent-identity.ts)
2. For personal binding, require a `personal` owner whose ID equals the verified browser subject in the same NyxID installation. When registering widget tools, read the SDK-verified `widget.access?.ownerType` and `widget.access?.ownerId`. The widget supports `data-owner-id` for a personal binding and `data-catalog-services` for required catalog identities. Configure the expected identity before connecting and re-create the widget on account or workspace switches. The backend must independently authorize protected operations.
3. For an organization-owned key, verify the organization ID and the user’s current membership and role for the requested resource. A person who approved a key, the organization that owns it and the person using the browser can be different principals. Check service and operation scope as well as access to that resource. Deny access when identity, membership or scope cannot be verified.
4. Exercise mismatched personal accounts, an organization member with insufficient permissions, a revoked child, an expired browser session and an account change in another tab. A failed binding must leave the protected action unavailable. Show the person which account or connection to change and which access will be revoked when they disconnect. [Agent Key login in NyxID](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/auth_agent_key_login_service.rs)

</details>

<details>
<summary>Runtime architecture, storage and scaling</summary>

### Runtime architecture

```text
Browser
|
+-- React / TypeScript
|   +-- HTTPS --> chrono-cd ingress (one origin)
|                 |
|                 +-- /     --> Web (Nginx) --> HTML / JS / CSS
|                 |
|                 +-- /api  --> Rust API (Axum + Tokio)
|                               +-- Login and roles --> NyxID
|                               +-- Grants and discussions --> MongoDB
|                               +-- Signed proxy assertions
|                                   +-- ReplayGuard (Kameo, per process)
|                                       +-- EventStore --> MongoDB (default) or Redis Streams
|                                       +-- StateStore --> MongoDB (snapshots)
|
+-- Nyx Assistant SDK
    +-- Authorization --> NyxID
    +-- Voice call (microphone + playback) <-- WebRTC --> Voice provider
```

Each API process shares one Kameo `ReplayGuard` across its users. Replicas with the same issuer, audience and service ID use the same event stream. The actor accepts an assertion only after the selected event store durably appends it at the expected revision. The stream tracks up to 10,000 unexpired assertion IDs across replicas. Three calls using fresh assertions occupy three entries. On restart, the actor loads the latest snapshot and replays subsequent events. [Snapshot and log retention](../api/README.md#assertion-recovery)

### Choosing storage and scaling the service

Choose the point at which a command may return success, then select event storage and a query index.

| Workload | Write path | Success means | Recovery and consistency | Query path | Scale by |
| --- | --- | --- | --- | --- | --- |
| Comments, settings, forms | Conditional MongoDB update | Database acknowledged the write | Atomic document update under the chosen write concern | MongoDB compound index | Stateless API replicas |
| Temporary room or game state | `Entity::memory()` | Local state applied | Reopening starts empty, one owner per entity | Actor memory | Assign rooms or sessions to owners |
| Ordered, single-owner updates | `write_behind` or `write_behind_with_queue` + MongoDB or Redis EventStore | Queue admission confirmed | See the queue choices below. `flush()` waits for journal and consumption confirmation | Owner memory or persisted projection | Independent streams |
| Order transitions, one-use assertions | `Entity::open` + MongoDB | Expected revision persisted, then state applied | Competing replicas re-evaluate commands. Recover from snapshot and tail | Authoritative state or MongoDB index | Independent order, tenant or service streams |
| Ordered commands with a Redis journal | `Entity::open` + Redis Streams | Configured disk acknowledgements received, then state applied | MongoDB snapshot and event tail. Failover must preserve confirmed writes | Authoritative state or a read model | Independent streams |
| Filtered lists, sorting, cursor pagination | Either persistent event store + `MongoProjection` | Writer acknowledges per its mode. Projection follows | Retry and rebuild versioned documents | MongoDB compound index | Read replicas and projection consumers |
| Full text, relevance, search aggregations | Either persistent event store + `ElasticsearchProjection` | Writer acknowledges per its mode. Search follows index refresh | External versions protect documents from late workers | Elasticsearch index | Search nodes, index shards and consumers |

Each write-behind stream has one writer. Choose the queue independently of the EventStore. For example, Redis Streams can feed a MongoDB journal with MongoDB snapshots. Memory-only and durable-first actors use their existing constructors. The template’s ReplayGuard uses durable-first writes so that replicas agree on each one-use assertion.

```text
Entity.execute
  |
  +--> WriteQueue [memory (default) | Redis Streams | Kafka]
         | admission OK --> command returns success
         v
       FIFO worker --> EventStore [MongoDB | Redis Streams]
         |                |
         | durable append | idle snapshot --> StateStore [MongoDB]
         v
       acknowledge delivery (pop | XDEL | commit offset)
```

| Write queue | When the command succeeds | Recovery after process exit |
| --- | --- | --- |
| Bounded memory (default) | Local state was applied and the FIFO accepted the event | Recover the persisted prefix. Pending events in memory are lost. Suitable for rebuildable counters. |
| Redis Streams | XADD received AOF confirmation from the primary and configured replicas | Reopen the same dedicated stream. XDEL follows a confirmed journal append. Failover must promote a replica that contains confirmed writes. |
| Kafka (optional feature) | The idempotent producer received `acks=all` | Reuse the dedicated ordered partition and stable group. Commit the offset after journal confirmation. Set replication and minimum in-sync replicas for the required durability, disable compaction and retain enough time and bytes for the longest outage and backlog. |

All three actor modes share `execute`. Write-behind rejects new commands at capacity and allows one additional in-flight write. A new owner restores the snapshot and journal, then verifies and drains outstanding deliveries before accepting commands. To change queues, stop admission, successfully `flush()` and retire the old writer before transferring ownership. Recover an uncertain enqueue or append using the original queue.

In the order example, set `ORDER_WRITE_MODE=write_behind`. Choose `WRITE_QUEUE_PROVIDER=memory|redis|kafka`. The default is `memory`. Redis and Kafka have their own connection settings. For Kafka, enable the Cargo feature `kafka`. [Provider settings and runnable example](https://github.com/ChronoAIProject/chrono-kameo-es/tree/v0.3.0#执行一条命令)

Use ordinary MongoDB documents for discussions, comments and OAuth grants. The template already checks permissions against current documents. Its public feed uses a compound index on `visibility` and `_id` for cursor pagination. Add API replicas behind the load balancer as traffic grows. Check query plans, connection counts and database capacity alongside API CPU.

Use an event-sourced Kameo actor when commands for the same business entity must agree on their order, or when the business needs to reconstruct past decisions. ReplayGuard records one-use assertions. An order service can put each order in its own stream. Independent streams can run on different workers. A single hot stream still serializes writes. ReplayGuard currently shares a stream per issuer, audience and service, so adding API replicas alone cannot increase that stream’s write capacity.

For a separate read model, a projection worker reads a snapshot and later events and writes a versioned query document. **MongoDB** supports indexed filtering, sorting and cursor pagination. **Elasticsearch** supports tokenized text, relevance ranking and search aggregations. Both accept retryable updates and preserve newer versions when workers finish out of order. Queue jobs by stream ID, retry failed jobs and reconcile missed streams. Use authoritative state for authorization and decisions that must see a just-committed write.

The deployment platform controls automatic scaling. On Kubernetes with resource requests and the metrics API, an HPA can scale the API Deployment by CPU. A queue-based autoscaler can scale workers by backlog or the age of their oldest pending job. Pick limits against the database connection budget. The chrono-cd tenant deployment used by this template has a fixed replica count. The platform’s internal scope supports `autoscaling: {min_replicas, max_replicas, cpu_utilization}`. Production throughput and autoscaling thresholds for this app have not been measured.

The shared Rust library owns the event and snapshot providers and both projection implementations. The template supplies its own commands and events. [Library and runnable Kameo order example](https://github.com/ChronoAIProject/chrono-kameo-es)

</details>

[简体中文](identity.zh.md) · [Template quick start](../README.md)
