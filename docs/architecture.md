# Architecture and data

**English** · [简体中文](architecture.zh.md)

Follow requests through the web app and API, then choose how your own app acknowledges writes, recovers state and serves queries.

<a id="business-design"></a>

## Designing for the default deployment

**The template has no Redis by default.** Its first-create spec provisions MongoDB alone, and local development uses MongoDB. Check the target deployment before selecting a store. Redis Streams provider support and a Redis service in CI describe capabilities of the library and test environment. [First-create spec](../infra/chrono-cd/release.mjs) · [Local and deployment configuration](../infra/chrono-cd/README.md)

For example, the discussion API authorizes a reply, conditionally updates the topic in MongoDB and returns 201 after the write matches and succeeds. Another replica can read the reply after a restart. A single-use proxy assertion needs cross-replica deduplication. ReplayGuard appends the event at the expected version in the default MongoDB journal. Both operations work with the default resources. [Discussion writes](../api/src/discussions.rs) · [ReplayGuard](../api/src/replay.rs)

For online fan-out, leased state or a hot cache, record the permitted message loss, expiry semantics or measured origin cost in the feature issue. Check Redis availability for that deployment. A recoverable write queue also requires an explicit Redis Streams durability and takeover policy. [Business design workflow and demos](../.agents/skills/app-frameworks/SKILL.md)

## Runtime architecture

```text
Browser
|
+-- React / TypeScript
|   +-- HTTPS --> chrono-cd ingress (one origin)
|                 |
|                 +-- /     --> Web (Nginx) --> HTML / JS / CSS
|                 |
|                 +-- /api  --> Rust API (summer-web + Axum + Tokio)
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

Browser requests to `/` load the web interface. Requests to `/api` reach the Rust service on the same HTTPS origin. The API uses NyxID for sign-in and organization roles and MongoDB for OAuth grants and discussions. Each voice call has its own microphone track and WebRTC connection. Hanging up releases both in the browser. [Deployment routing](../infra/chrono-cd/README.md#services) · [Identity and Assistant guide](identity.md)

### Watch one actor from two tabs

Run `mise run app-dev` and open `/en/developers/architecture` in two tabs. On a single API replica the second tab brings the count to 2 in both tabs. Close it and the first tab receives 1. One person can hold several example connections.

The browser upgrades a same-origin request to `/api/v1/live/connections` (WSS over HTTPS). The template enables the `ws` feature of `summer-web` on its existing Axum router. After each upgrade, a Kameo actor creates a Tokio `watch` subscription, counts active subscriptions and publishes a complete snapshot such as `{"connections":2}`. Each socket sends its own frames, handles heartbeats and releases its subscription on exit. Reconnection gets the current snapshot and a slow reader can skip intermediate counts. Vite forwards upgrades locally and the deployed ingress routes `/api` directly to the API. [Server](../api/src/presence.rs) · [Browser example](../web/src/LiveConnections.tsx)

This pattern also fits public rankings or progress totals when an open page needs each new calculation. Send the latest successful result on connection and notify readers when the actor publishes a replacement. Events that require individual delivery or audit need durable storage and a resume cursor. Authorize and filter personalized results for each subscriber. Label the scope of any per-replica state.

Derived sites compose their own navigation and product pages in `web/src/main.tsx`. Call `useAccountShell(page, locale, config)` once at the application root. Place its `menu` in the header and render `content ?? hostPage` in the page outlet. The shell provides the browser account session, title and content for `account`, `admin` and `permission-guide`. A host may add account subpages like `account/agent-activity` and render them with the same session.

### Extending the API

The API reads `APP_CONFIG_PATH` (default `../app.config.json`) and the deployment environment into one shared `Application`. The Rust entry point registers that instance with summer-rs and mounts its Axum routes with `WebPlugin`. The public `GET /api/app` handler reads the shared settings through `Component<App>`. Add a business route to the existing router to use the same database and identity verifier. Register its organization action in `permissions::ACTIONS` when the application needs an administrator-managed grant. [Service assembly](../api/src/main.rs) · [Public configuration handler](../api/src/catalog.rs) · [Organization actions](../api/src/permissions.rs)

The host binds `PORT` (default 3001) and serves the finalized router. Bind errors propagate to the process exit. Application-specific workers can run alongside that server. Each protected operation verifies the caller with NyxID and reads the current MongoDB policy. Casbin reuses its compiled enforcer while the policy matches, so an administrator’s edit takes effect on the next request.

### ReplayGuard

Each API process shares one Kameo `ReplayGuard` across its users. Replicas with the same issuer, audience and service ID use the same event stream. The actor accepts an assertion only after the selected event store durably appends it at the expected revision. The stream tracks up to 10,000 unexpired assertion IDs across replicas. Three calls using fresh assertions occupy three entries. On restart, the actor loads the latest snapshot and replays subsequent events. [Assertion recovery, snapshot and log retention](../api/README.md#assertion-recovery) · [Identity guide](identity.md) The official order example uses the same durable-first mode to resolve concurrent commands against a shared journal. [Order example](https://github.com/ChronoAIProject/chrono-kameo-es/blob/v0.5.1/examples/order.rs)

## Choosing storage and scaling the service

Choose the point at which a command may return success, then select event storage and a query index.

| Workload | Write path | Success means | Recovery and consistency | Query path | Scale by |
| --- | --- | --- | --- | --- | --- |
| Comments, settings, forms | Conditional MongoDB update | Database acknowledged the write | Atomic document update under the chosen write concern | MongoDB compound index | Stateless API replicas |
| Temporary room or game state | `Entity::memory()` | Local state applied | Reopening starts empty, one owner per entity | Actor memory | Assign rooms or sessions to owners |
| Ordered, single-owner updates | `Entity::write_behind` or `Entity::write_behind_with_queue` + MongoDB or Redis EventStore | Local state applied and queue admission confirmed | See the queue choices below. `flush()` waits for journal and consumption confirmation | Owner memory or persisted projection | Independent streams |
| Order transitions, one-use assertions | `Entity::open` + MongoDB | Expected revision persisted, then state applied | Competing replicas re-evaluate commands. Recover from snapshot and tail | Authoritative state or MongoDB index | Independent order, tenant or service streams |
| Ordered commands with a Redis journal | `Entity::open` + Redis Streams | Expected revision appended with configured disk acknowledgements, then state applied | MongoDB snapshot and event tail. Failover must preserve confirmed writes | Authoritative state or a read model | Independent streams |
| Filtered lists, sorting, cursor pagination | Either persistent event store + `MongoProjection` | Writer acknowledges per its mode. Projection follows | Retry and rebuild versioned documents | MongoDB compound index | Read services and projection consumers |
| Full text, relevance, search aggregations | Either persistent event store + `ElasticsearchProjection` | Writer acknowledges per its mode. Search follows index refresh | External versions protect documents from late workers | Elasticsearch index | Search nodes, index shards and consumers |

### Write-behind queues

Each write-behind stream has one writer. Choose the queue independently of the EventStore. For example, Redis Streams can feed a MongoDB journal with MongoDB snapshots. Memory-only and durable-first actors use their existing constructors. The template’s ReplayGuard uses durable-first writes so that replicas agree on each one-use assertion.

```text
Entity.execute
  |
  +--> WriteQueue [memory (default) | Redis Streams | Kafka]
         | local state applied + admission confirmed --> command returns success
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
| Redis Streams | Local state was applied and XADD received AOF confirmation from the primary and configured replicas | Reopen the same dedicated stream. XDEL follows a confirmed journal append. Failover must promote a replica that contains confirmed writes. |
| Kafka (optional feature) | Local state was applied and the idempotent producer received `acks=all` | Reuse the dedicated ordered partition and stable group. Commit the offset after journal confirmation. Set replication and minimum in-sync replicas for the required durability, disable compaction and retain enough time and bytes for the longest outage and backlog. |

All three actor modes share `execute`. Write-behind rejects new commands at capacity and allows one additional in-flight write. A new owner restores the snapshot and journal, then verifies and drains outstanding deliveries before accepting commands. To change queues, stop admission, successfully `flush()` and retire the old writer before transferring ownership. Recover an uncertain enqueue or append using the original queue.

In the order example, set `ORDER_WRITE_MODE=write_behind`. Set `WRITE_QUEUE_PROVIDER` to `memory`, `redis` or `kafka`. The default is `memory`. Redis and Kafka have their own connection settings. For Kafka, enable the Cargo feature `kafka`. [Provider settings and runnable example](https://github.com/ChronoAIProject/chrono-kameo-es/tree/v0.5.1#执行一条命令)

### Discussion writes and assertion claims

Discussion writes decode authorized JSON into a Serde request type and run its `validator::Validate` field rules through `validated`. Title, thread body and comment body rules call the production Verus contract in `access_policy::discussion_text`. A partial edit validates each supplied field. An explicit null returns HTTP 400. Derived applications can declare their own custom rules on their request types. [Discussion handlers](../api/src/discussions.rs) · [Validation entry point](../api/src/main.rs)

Use ordinary MongoDB documents for discussions, comments and OAuth grants. The template already checks permissions against current documents. Posting a reply returns HTTP 201 after MongoDB acknowledges a conditional update that matches the thread. After an API restart, the next request reads the thread and its replies from the same MongoDB collection. Add API replicas behind the load balancer as traffic grows. Check query plans, connection counts and database capacity alongside API CPU. [Discussion spaces and storage](../api/README.md#discussion-spaces)

Use an event-sourced Kameo actor when commands for the same business entity must agree on their order, or when the business needs to reconstruct past decisions. ReplayGuard records one-use assertions. An order service can put each order in its own stream. Independent streams can run on different workers. A single hot stream still serializes writes. ReplayGuard currently shares a stream per issuer, audience and service, so adding API replicas alone cannot increase that stream’s write capacity.

### Cursor pagination and indexes

The template uses summer 0.7.2 and summer-web 0.7.3 to wire the Axum API. The MongoDB Rust driver 3.10.2 runs the discussion queries and creates their indexes. For SQL applications using MySQL, PostgreSQL or SQLite, Summer's SeaORM plugin provides `PaginationExt::page`. It accepts a page number and size, counts the matching rows, then fetches that page with SQL `LIMIT` and `OFFSET`. The MongoDB feed serves the browser's “load more” action with the last visible thread ID as its continuation. [Template dependencies](../api/Cargo.lock) · [Summer WebPlugin](https://docs.rs/summer-web/0.7.3/summer_web/struct.WebPlugin.html) · [Summer SQL pagination](https://github.com/summer-rs/summer-rs/blob/018aeee8c9b483a0f4851f14e9761c876cb544cc/summer-sea-orm/src/pagination.rs#L254) · [SeaORM query](https://github.com/SeaQL/sea-orm/blob/2.0.0-rc.38/src/executor/paginator.rs#L45)

The public feed filters on `visibility: "public"`, sorts by the immutable, unique `_id` descending and reads up to 21 documents. For a page size of 20, the 21st document tells the API to return the 20th ID as `nextCursor`. The next request sends it as `before`, keeps the same space and filters, and adds `_id < ObjectId(before)`. A page with at most 20 matches returns a null cursor. When adapting this to a non-unique sort field, add a stable unique tie-breaker and carry both fields in the cursor, range condition and index. [Thread query](../api/src/discussions.rs) · [Page boundary](../api/src/pagination.rs) · [MongoDB range pagination](https://github.com/mongodb/docs/blob/8240438911cf7b2a75f7609fb9a9f21c0034b05d/source/reference/method/cursor.skip.txt#L113)

The `public_feed` index orders keys by `{visibility: 1, _id: -1}`. The personal and organization feeds use `owner_feed` on `{ownerType: 1, ownerId: 1, _id: -1}`. In both cases equality on the leading fields lets MongoDB seek to the cursor and read the next matching keys in order. [Index definitions](../api/src/store.rs) · [MongoDB compound index ordering](https://github.com/mongodb/docs/blob/8240438911cf7b2a75f7609fb9a9f21c0034b05d/source/tutorial/equality-sort-range-guideline.txt)

To measure a deep page, set `before` in mongosh to the cursor string returned by a preceding page late in a representative public feed. For the first-page measurement, omit the `_id` condition. Keep the data, filters, projection and limit the same for both runs.

```javascript
db.discussionThreads.find(
  { visibility: "public", _id: { $lt: ObjectId(before) } },
  { comments: 0, body: 0 }
).sort({ _id: -1 }).limit(21).explain("executionStats")
```

Check the winning plan to see which index the `IXSCAN` uses and whether a separate `SORT` appears. Expect `public_feed` for this query. The index can supply this order directly. For a full page with more results, compare `totalKeysExamined` and `totalDocsExamined` with the 21 documents returned by the query. Counts close to 21 at both depths show that the server reached the page without scanning through earlier pages. Additional filters may require more candidates. For lists that compute eligibility in an aggregation, measure the complete pipeline, including lookups and filters before the limit. [MongoDB execution statistics](https://github.com/mongodb/docs/blob/8240438911cf7b2a75f7609fb9a9f21c0034b05d/source/reference/explain-results.txt)

### Query projections and autoscaling

For a separate read model, a projection worker reads a snapshot and later events and writes a versioned query document. **MongoDB** supports indexed filtering, sorting and cursor pagination. **Elasticsearch** supports tokenized text, relevance ranking and search aggregations. Both accept retryable updates and preserve newer versions when workers finish out of order. Queue jobs by stream ID, retry failed jobs and reconcile missed streams. Use authoritative state for authorization and decisions that must see a just-committed write. [Projection implementations and examples](https://github.com/ChronoAIProject/chrono-kameo-es/tree/v0.5.1#构建查询投影)

The deployment platform controls automatic scaling. On Kubernetes with resource requests and the metrics API, an HPA can scale the API Deployment by CPU. A queue-based autoscaler can scale workers by backlog or the age of their oldest pending job. Pick limits against the database connection budget. The chrono-cd tenant deployment used by this template has a fixed replica count. The platform’s internal scope supports `autoscaling: {min_replicas, max_replicas, cpu_utilization}`. Production throughput and autoscaling thresholds for this app have not been measured. [Kubernetes Horizontal Pod Autoscaling](https://kubernetes.io/docs/concepts/workloads/autoscaling/horizontal-pod-autoscale/)

The shared Rust library owns the event and snapshot providers and both projection implementations. The template supplies its own commands and events. [Library and runnable Kameo order example](https://github.com/ChronoAIProject/chrono-kameo-es/tree/v0.5.1)
