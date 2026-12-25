# 架构与数据

[English](architecture.md) · **简体中文**

沿请求路径了解网页与 API 如何配合，再为自己的应用选择写入确认、状态恢复和查询方式。

<a id="business-design"></a>

## 业务设计从默认部署开始

**模板首次部署只申请 MongoDB。** 本地 `mise run app-dev` 同时运行 MongoDB 和 Redis，便于验证不同部署的故障场景。设计新业务时，先核对目标部署已开通的资源。技术库支持 Redis Streams、或 CI 为用例启动 Redis，都不能证明应用部署已开通 Redis。[首次创建规格](../infra/chrono-cd/src/release.rs) · [本地与部署配置](../infra/chrono-cd/README.zh.md)

例如，用户提交讨论回复时，API 校验权限，按话题条件更新 MongoDB，命中并写成后返回 201。换副本或重启后仍可从同一文档读回。一次性代理断言另有跨副本判重需求，ReplayGuard 按签发方、受众、服务和断言编号在默认 MongoDB 中领取唯一记录，得到多数派日志确认后才接受。两条路径都可以在模板默认配置上验收。[讨论读写](../api/src/discussions.rs) · [断言重放保护](../api/src/replay.rs)

派生应用需要在线广播、带租期的跨副本状态或热点缓存时，在需求 Issue 写明允许错过的消息、到期语义或实测回源成本，再核对该应用的 Redis 配置。需要可恢复的写入队列时，还要验证 Redis Streams 的刷盘和接管条件。[业务设计步骤与完整 DEMO](../.agents/skills/app-frameworks/SKILL.md)

## 运行时架构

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
|                                   +-- Cached issuer public keys (per process)
|                                   +-- One key per assertion --> Redis or MongoDB
|
+-- Nyx Assistant SDK
    +-- Authorization --> NyxID
    +-- Voice call (microphone + playback) <-- WebRTC --> Voice provider
```

浏览器访问 `/` 加载网页，访问同一 HTTPS 源下的 `/api` 则由 Rust 服务处理。API 通过 NyxID 处理登录和组织角色，在 MongoDB 中保存 OAuth 授权和讨论。每通电话使用自己的麦克风轨道和 WebRTC 连接，挂断时在浏览器中释放两者。[部署路由](../infra/chrono-cd/README.zh.md#服务) · [身份与助手指南](identity.zh.md)

### 在两个标签页观察同一个 actor

用 `mise run app-dev` 启动模板，在多个标签页打开 `/zh/developers/architecture`。每次 WebSocket 握手会轮转副本。每个页面显示同一副本的连接数，连到不同副本的两个页面可能各自只看到 1。重连时按新副本的快照显示。

浏览器向同源 `/api/v1/live/connections` 发起 WebSocket 握手，HTTPS 站点使用 WSS。模板开启 `summer-web` 的 `ws` 功能，由现有 Axum 路由处理升级。每次成功升级后，Kameo actor 创建一个 Tokio `watch` 订阅，按订阅数发布完整快照，例如 `{"connections":2}`。连接任务独立发送首帧和更新、处理心跳并在退出时归还订阅。重连直接获取当前快照，慢读者只需处理最新值。开发代理转发升级请求，部署时由现有 `/api` 入口直达服务。[服务端实现](../api/src/presence.rs) · [网页示例](../web/src/LiveConnections.tsx)

这条路径也适用于计算完成后要更新已打开页面的公开榜单或进度汇总。把 actor 最近一次成功的结果作为首帧，只在发布新结果时通知读者。需要逐条交付或审计的事件应从带游标的持久记录恢复；含个人字段的结果应按订阅者鉴权和筛选。副本各自维护的状态应在界面标明范围。

派生站点在 `web/src/main.tsx` 编排自己的导航与产品页。在应用根组件调用一次 `useAccountShell(page, locale, config)`，将返回的 `menu` 放入页头，在页面区域渲染 `content ?? hostPage`。共享模块持有浏览器账号会话，为 `account`、`admin` 和 `permission-guide` 提供标题与内容。宿主可继续使用同一会话渲染 `account/agent-activity` 等自己的子页面。

### 扩展 API

在 `operations` 组挂业务路由，各操作按资源核对身份。若需要恢复会话，先在该组准备身份，再执行依赖身份的检查。登录、回调和退出留在 `browser` 组。目录中的公开配置不依赖旧会话，`/api/v1/me` 仍自行核验代理身份。合并后统一加安全头与请求记录。

排查失败时，按响应的 `X-Request-Id` 查找 `request_id`。服务端为每次请求生成新编号。公钥和组织资料 GET 首次等响应头满四秒时可用剩余时间补读一次，读取响应体仍受原八秒期限限制。部署重启时，停止 HTTP 监听并同时通知在线计数连接以 1012 关闭，未结束的 HTTP 请求不会拖延通知。单连接握手上限两秒，整体收尾上限三秒，之后等待 Presence 退出。

API 读取 `APP_CONFIG_PATH`（默认 `../app.config.json`）和部署环境，构建共享的 `Application`。Rust 入口将该实例登记到 summer-rs，通过 `WebPlugin` 装配 Axum 路由。公开接口 `GET /api/app` 用 `Component<App>` 取得共享配置。将新业务路由挂入现有路由树即可复用数据库和身份校验器。需要管理员分配授权的操作，同时登记到 `permissions::ACTIONS`。[服务装配](../api/src/main.rs) · [公开配置接口](../api/src/catalog.rs) · [组织操作](../api/src/permissions.rs)

应用监听 `PORT`（默认 3001）并运行装配好的路由。端口绑定失败会使进程以错误状态退出。派生应用的后台任务可与 HTTP 服务一同运行。受保护的业务操作通过 NyxID 核验身份，并读取 MongoDB 当前策略。策略相同时 Casbin 复用已编译的执行器，管理员的修改在下一次请求生效。

### ReplayGuard

各 API 进程使用签发方公钥的缓存快照验签。刷新公钥期间，其他请求仍可用有效的缓存公钥验签。所有副本共用同一 Redis 或 MongoDB 存储，按签发方、受众、服务和断言编号分别领取。只有存储确认写入后，副本才接受断言。重启的进程直接使用同一批记录。[断言存储与升级](../api/README.zh.md#断言状态恢复) · [身份指南](identity.zh.md)

### 查找同版 chrono-kameo-es 恢复示例

在本地 [`api/Cargo.lock`](../api/Cargo.lock) 中找到 `name` 为 `chrono-kameo-es` 的包，读取 `version` 和 `source` 里 `#` 后的提交号。本例是 0.5.1（`3aff548`）。如果本地记录不同，用锁文件中的完整提交号替换下面两个示例链接中 `/blob/` 后的提交号。

[`api/src/replay_bridge.rs`](../api/src/replay_bridge.rs) 导入 `chrono_kameo_es`。API 默认按上文的键领取断言。只有在滚动升级时启用 `NYXID_REPLAY_BRIDGE=true`，才会同时在原事件流中领取断言。

要核对事件恢复，请用专用 MongoDB 数据库运行[三节点订单示例](https://github.com/ChronoAIProject/chrono-kameo-es/blob/3aff54898c949289df2624ac531b21a242eb3276/README.md#三节点订单集群)。停止订单宿主并更新成员名单后，幸存节点应仍能读到唯一一次发货，版本保持 `revision=1`。模板的 `mise run app-dev check` 检查单副本停机期间的 API 可用性，不会重放订单事件。[恢复步骤与保证](https://github.com/ChronoAIProject/chrono-kameo-es/blob/3aff54898c949289df2624ac531b21a242eb3276/docs/storage-contracts.md#三节点订单示例)

## 业务选型与自动扩容

先选**哪一步完成后可以向调用方返回成功**，再选事件存放位置和读侧索引。每行是一套可直接采用的组合。

| 业务场景 | 写入路径 | 成功时刻 | 崩溃恢复与一致性 | 查询路径 | 扩容单位 |
| --- | --- | --- | --- | --- | --- |
| 评论、账户设置、普通表单 | 直接条件更新 MongoDB | 数据库确认写入 | 按文档原子更新，按配置的写关注恢复 | MongoDB 复合索引 | 无状态 API 副本 |
| 临时房间、单局辅助状态 | `Entity::memory()` | 内存状态更新完成 | 重启清空；同一实体由单个进程处理 | actor 内存 | 按房间或会话分配所有者 |
| 单写者处理的有序更新 | `Entity::write_behind` 或 `Entity::write_behind_with_queue` + MongoDB 或 Redis 事件库 | 内存状态已更新，选定的队列已确认入队 | 各队列的恢复语义见下表，`flush()` 等待事件写入与消费确认 | 所有者内存或持久化投影 | 按独立业务流分片 |
| 订单状态 | `Entity::open` + MongoDB | 预期版本追加已持久化，内存已更新 | 跨副本版本竞争时重新求值，可从快照与尾部恢复 | 权威状态或 MongoDB 索引 | 独立订单、租户或服务流 |
| 有顺序要求且选用 Redis 日志 | `Entity::open` + Redis Streams | 预期版本追加并取得配置的刷盘确认，内存已更新 | 快照存 MongoDB；故障切换要提升含已确认写入的副本 | 权威状态或独立读模型 | 多流并行，同一流保持有序 |
| 可延迟的筛选、排序、分页 | 任一持久化事件组合 + `MongoProjection` | 写侧按所选模式确认，投影稍后可见 | 按版本更新查询文档，任务可重试和重建 | MongoDB 复合索引 | 独立读服务与投影消费者 |
| 分词、相关性排序、多维聚合 | 任一持久化事件组合 + `ElasticsearchProjection` | 写侧按所选模式确认，索引刷新后可搜索 | 外部版本阻止迟到任务覆盖新文档 | Elasticsearch 索引 | 搜索节点、索引分片和投影消费者 |

### 异步写回队列

每条异步写回流由一个写者负责。队列和 EventStore 独立选择，例如队列用 Redis Streams，事件用 MongoDB，快照也用 MongoDB。纯内存 actor 和持久化优先模式直接调用原有入口。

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

| 写回队列 | 命令何时返回成功 | 进程退出后怎样恢复 |
| --- | --- | --- |
| 有界内存（默认） | 内存状态已更新，事件已入队 | 从 EventStore 恢复已写入的前缀，内存中待写的事件会丢失。适合可重建的计数。 |
| Redis Streams | 内存状态已更新，入队的 XADD 已获主节点及配置副本的 AOF 刷盘确认 | 新写者读取同一专属 stream。事件库确认追加后才 XDEL。故障切换须提升含已确认写入的副本。 |
| Kafka（可选 feature） | 内存状态已更新，幂等生产者收到 `acks=all` 确认 | 每条流独占一个有序分区，新写者复用消费组。事件库确认追加后才提交 offset。按耐久性要求配置复制因子和最少同步副本，关闭日志压缩，保留期及容量须覆盖最长停机与积压。 |

三种 actor 模式共用 `execute`。异步写回在队列满时拒绝新命令，等待容量之外最多还有一条事件正在写入。重启时先恢复快照与日志，再依次核对并处理待确认事件，完成后才接新命令。切换队列前，停接新命令，等旧写者 `flush()` 成功并退出，再交接同一条流。若入队或追加结果未知，先用原队列恢复。

运行订单示例时，设定 `ORDER_WRITE_MODE=write_behind`，再通过 `WRITE_QUEUE_PROVIDER` 选择 `memory`（默认）、`redis` 或 `kafka`。Redis 和 Kafka 各用自己的连接配置。选用 Kafka 时开启同名 Cargo feature。[连接配置和运行示例](https://github.com/ChronoAIProject/chrono-kameo-es/tree/v0.5.1#执行一条命令)

### 讨论写入与断言判重

讨论区在鉴权后将 JSON 解码为 Serde 请求类型，通过 `validated` 执行 `validator::Validate` 字段规则。话题标题、正文和评论的自定义规则都调用有 Verus 契约的生产函数 `access_policy::discussion_text`。部分编辑逐项校验传入字段，显式传入 null 会收到 HTTP 400。派生应用可以在自己的请求类型上声明自定义规则。[讨论入口](../api/src/discussions.rs) · [字段验证入口](../api/src/main.rs)

**普通读写用 MongoDB。** 讨论、评论和 OAuth 授权只需要当前状态。模板直接按文档检查权限。发布回复时，MongoDB 确认条件更新命中目标话题后，API 才返回 HTTP 201。API 重启后，下一次请求仍从同一 MongoDB 集合读取话题和回复。流量增加时，负载均衡可把请求分给多个 API 副本，同时要核对查询计划、连接数和数据库容量。[讨论空间与存储](../api/README.zh.md#讨论空间)

**需要命令顺序或历史恢复时用 Kameo 事件溯源。** 订单系统可以每个订单一条流，独立订单交给不同 worker 并行处理。同一热点流的写入仍要串行。[订单示例](https://github.com/ChronoAIProject/chrono-kameo-es/blob/v0.5.1/examples/order.rs)

### 游标分页与索引

模板用 summer 0.7.2 和 summer-web 0.7.3 装配 Axum API，由 MongoDB Rust 驱动 3.10.2 执行讨论查询并创建索引。使用 MySQL、PostgreSQL 或 SQLite 的 SQL 应用可采用 Summer SeaORM 插件的 `PaginationExt::page`。它接收页码和页长，先统计符合条件的总行数，再用 SQL `LIMIT` 和 `OFFSET` 读取指定页。MongoDB 讨论列表用本页最后一个可见话题的 ID 响应网页的“加载更多”。[模板依赖](../api/Cargo.lock) · [Summer WebPlugin](https://docs.rs/summer-web/0.7.3/summer_web/struct.WebPlugin.html) · [Summer SQL 分页](https://github.com/summer-rs/summer-rs/blob/018aeee8c9b483a0f4851f14e9761c876cb544cc/summer-sea-orm/src/pagination.rs#L254) · [SeaORM 查询](https://github.com/SeaQL/sea-orm/blob/2.0.0-rc.38/src/executor/paginator.rs#L45)

公开话题按 `visibility: "public"` 筛选，以唯一且不可变的 `_id` 降序排列，最多读取 21 条。每页展示 20 条，读到第 21 条时，API 将第 20 条的 ID 作为 `nextCursor` 返回。下一次请求将它作为 `before`，沿用同一空间和筛选条件，增加 `_id < ObjectId(before)`。符合条件的记录不超过 20 条时，游标为 null。如果派生应用按可能有重复值的字段排序，再加一个稳定且唯一的字段区分同值记录，把两者都写入游标、范围条件和索引。[话题查询](../api/src/discussions.rs) · [分页边界](../api/src/pagination.rs) · [MongoDB 范围分页](https://github.com/mongodb/docs/blob/8240438911cf7b2a75f7609fb9a9f21c0034b05d/source/reference/method/cursor.skip.txt#L113)

公开话题的 `public_feed` 索引按 `{visibility: 1, _id: -1}` 排列。个人和组织话题使用 `owner_feed`，键为 `{ownerType: 1, ownerId: 1, _id: -1}`。两种查询都先按前导字段等值筛选，MongoDB 可以定位到游标，再沿索引顺序读取后续记录。[索引定义](../api/src/store.rs) · [MongoDB 复合索引字段顺序](https://github.com/mongodb/docs/blob/8240438911cf7b2a75f7609fb9a9f21c0034b05d/source/tutorial/equality-sort-range-guideline.txt)

从有代表性的一组公开话题中，取靠后某页返回的游标字符串，在 mongosh 中赋给 `before`，运行下列深页查询。测量首页时省略 `_id` 条件。两次使用同一批数据、筛选、投影和条数上限。

```javascript
db.discussionThreads.find(
  { visibility: "public", _id: { $lt: ObjectId(before) } },
  { comments: 0, body: 0 }
).sort({ _id: -1 }).limit(21).explain("executionStats")
```

在获选计划中查看 `IXSCAN` 使用的索引是否为 `public_feed`，以及是否出现单独的 `SORT` 阶段。这个索引本身就能提供所需顺序。对仍有后续记录的满页，把 `totalKeysExamined`、`totalDocsExamined` 与查询返回的 21 条记录比较。首页和深页扫描数都接近 21，表明数据库能直接定位到该页。增加筛选条件可能需要检查更多候选记录。如果列表通过聚合判断哪些记录可见，测量完整管道，把条数限制之前的关联查询与筛选也计入。[MongoDB 执行统计](https://github.com/mongodb/docs/blob/8240438911cf7b2a75f7609fb9a9f21c0034b05d/source/reference/explain-results.txt)

### 查询投影与自动扩容

**读写分离时按查询选择投影。** 投影 worker 按流 ID 从快照和后续事件恢复状态，再写入带版本的查询文档。按状态筛选、排序、游标分页可用 MongoDB 投影及复合索引。分词、相关性排序和搜索聚合可用 Elasticsearch。两种实现都能重试并防止旧版本覆盖新版本。业务队列负责投递、重试及遗漏流的对账。权限和要求立即看到刚提交写入的判断，直接读取权威状态。[投影实现和示例](https://github.com/ChronoAIProject/chrono-kameo-es/tree/v0.5.1#构建查询投影)

**自动扩缩容由部署平台执行。** Kubernetes 配置了资源请求和 Metrics API 后，可以用 HPA 按 CPU 扩缩 API 副本。投影 worker 可以按队列积压量或最旧任务等待时间扩缩。副本上限要计入数据库连接预算。模板当前所在的 chrono-cd 租户环境使用固定副本数。平台内部环境支持 `autoscaling: {min_replicas, max_replicas, cpu_utilization}`。本项目尚未测量生产吞吐或自动扩容阈值。[Kubernetes Pod 水平自动扩缩容](https://kubernetes.io/zh-cn/docs/concepts/workloads/autoscaling/horizontal-pod-autoscale/)

存储、快照及两种投影实现都在独立 Rust 库中。[独立库和可运行的 Kameo 订单示例](https://github.com/ChronoAIProject/chrono-kameo-es/tree/v0.5.1)
