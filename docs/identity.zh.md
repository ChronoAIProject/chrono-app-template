# 网站账号与助手授权

想回复话题，先到「账号」用 NyxID 登录。想让助手帮你找资料，在启用了 Nyx Assistant 的站点打开助手，选择「连接」并授权一把 Agent Key。两项操作可以独立完成。

## 按登录和连接状态选择下一步

- **未登录 · 助手未连接**

  可以浏览公开话题。要发言，前往「账号」登录。只想让助手帮忙查找公开内容，可以直接连接助手。
- **已登录 · 助手未连接**

  可以在「账号」核对自己的账户 ID，在讨论区回复公开话题。要使用文字或语音聊天，请打开助手并授权。
- **未登录 · 助手已连接**

  可以让助手打开工作室或查找公开话题。要让它读取自己的私有话题，请用拥有这把个人 Key 的账号登录网站。
- **已登录 · 助手已连接**

  可以让助手查找公开内容。要读取私有话题或代发回复，请确认个人 Key 属于当前登录账号。访问组织话题还需要相应角色。

## 切换账号或断开助手

在「账号」退出登录会清除本站会话，并删除这次会话用于查询组织角色的授权。换账号登录后，助手授权仍属于原来的 Key。

在 Nyx Assistant 选择「断开连接」会撤销本次授权的子凭据。父 Key 和其他子凭据各有自己的有效期。要换用另一把 Key，先断开再连接。如果撤销失败，请到 NyxID 核对子凭据状态。 [SDK 授权与撤销](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/919e98cbe38bfa83a87e306e597743c5c0c362e8/src/widget-auth.ts) · [NyxID 子凭据生命周期](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/auth_agent_key_login_service.rs)

## 开发者参考

<details>
<summary>网站登录与讨论权限</summary>

### 浏览器用户怎样登录

如果「账号」页提示本站尚未启用登录，应用所有者可从该页打开配置说明。

1. 应用所有者为当前部署注册保密 OAuth 客户端，并登记精确的回调路径 `/api/auth/nyxid/callback`。客户端 ID 标识这个应用。客户端秘密和 Cookie 加密密钥只保存在 API 服务端。
2. 访客在 NyxID 登录。API 用 PKCE S256 交换授权码，核对 state 和 nonce，验证 ID token 的签名、签发方、受众及有效期，再读取已核验的主体 ID 和显示名称。
3. API 设置加密的 HttpOnly 会话 Cookie。页面通过 `GET /api/auth/nyxid/session` 读取个人资料。会话最长一小时；ID token 提前到期时，会话随之到期。退出登录清除本机的应用会话。[配置与验证浏览器登录](../api/oauth.zh.md)

### 谁能打开讨论话题？

任何人都可以阅读公开话题，发评论需在本站登录。个人可以创建仅自己可见的私有话题。对于组织内部话题，API 核对访问令牌的主体，再向 NyxID 查询访问者的当前角色。观察者可以阅读，成员可以发起和回复内部话题，管理员还可以代表组织公开话题。管理员尝试公开话题时，已有的内部评论仍受保护。[讨论区权限](../api/README.zh.md#讨论空间)

</details>

<details>
<summary>助手授权、语音与页面工具</summary>

### 聊天挂件怎样取得授权

打开 **Nyx Assistant** 并点击**连接**，前往 NyxID 核对授权码、Key 所有者和服务列表。挂件预选创建专用 Key。「仅文字聊天」申请 `llm-nyx` 和 `chrono-llm-public` 的 `proxy` 权限。「文字＋语音通话」还会申请 `llm-openai`。SDK 核对实际获准的服务，并取得可以单独撤销的子凭据。父 Key 的秘密保存在 NyxID。[浏览器登录配置](../api/oauth.zh.md)

**文字与语音。** 在输入框中发送消息即可文字聊天。输入框为空时，点击通话按钮，挂件使用已授权的 OpenAI 连接建立新的 WebRTC 语音会话。点击拨号时，助手会立即向浏览器请求默认麦克风。找不到输入设备时会回到文字输入框，接入麦克风后可以重拨。在面板中关闭「启用语音通话」会挂断当前通话并隐藏拨号按钮，浏览器会记住本站的选择。每通电话都开启新会话，刷新会结束正在进行的通话。门户向处理文字或语音请求的模型提供工具说明和调用结果。通过工具读取私有讨论时，返回的讨论内容也会交给该模型。

**刷新后可以恢复什么。** 在支持的浏览器中，SDK 用 AES-GCM 加密子凭据，密文保存在本站 localStorage，不可导出的密钥保存在本站 IndexedDB。恢复前，SDK 会向 NyxID 核验凭据。无法使用安全存储时，子凭据仅放在当前页面内存中。SDK 将面板开合状态、输入草稿和最近的文字对话保存在标签页的 sessionStorage 中。重新核验授权后，挂件只恢复当前标签页、门户账户（或访客）与已验证助手授权对应的记录。切换账户或 Key 后会进入各自的对话。尚未完成的授权也可在原标签页到期前继续。点击**断开连接**可撤销助手子凭据。[SDK 会话存储](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/919e98cbe38bfa83a87e306e597743c5c0c362e8/src/widget-session.ts)

### 让助手操作门户

门户为文字聊天和临时语音通话登记页面工具。工具可以向模型返回数据，也可以操作当前页面。

| 对助手说 | 门户执行的操作 |
| --- | --- |
| “打开中文版身份指南” | 打开门户页面、读取身份指南或返回资源链接。语言列表来自门户登记。 |
| “用手机版预览画廊布局” | 修改工作室草稿与预览尺寸。重置会恢复已部署的默认值，导出会下载供开发者采用的配置文件。 |
| “我现在用的是哪个账户？” | 检查是否已登录。身份匹配的个人 Key 可以读取账户详情或退出登录。要登录时，助手打开账户页，由访客继续前往 NyxID。 |
| “看看最新的公开话题” | 打开指定讨论空间或话题，匿名分页读取公开话题和回复。列出个人和组织空间时使用门户账户。 |
| “回复这个话题” | 将所请求的回复提交到讨论 API。需要删除话题或回复时，页面会请访客确认删除目标及可见范围。 |

读取私有讨论或写入讨论，要求助手使用官方 NyxID 签发的个人 Key，且所有者与当前网页登录用户相符。API 执行时会检查会话，访问组织数据时还会核对当前角色。发表或编辑评论时，服务端核对话题的可见范围仍与访客先前看到的一致。如果另一标签页切换了账户或权限发生了变化，请用匹配的账户和 Key 重新打开讨论。[讨论区权限](../api/README.zh.md#讨论空间) · [工作室配置](../README.zh.md#选布局和配色)

</details>

<details>
<summary>服务调用、身份绑定与部署凭据</summary>

### 智能体怎样调用业务 API

应用所有者向 NyxID 登记应用的 HTTPS 根地址和 `/api/openapi.json`，开启签名身份传递，并为 API 配置签发方、JWKS 地址、受众及服务连接 ID。获授权的智能体通过这个连接调用 `GET /api/v1/me`。NyxID 为这次请求注入新的 `X-NyxID-Identity-Token`。API 验证签名、目标服务及有效期，通过共享事件流核对令牌 ID 尚未使用，随后返回 `subject` 和 `serviceId`。这条路径可以验证登记的连接。配置完成后，在浏览器直接访问会返回 401。新应用尚未启用身份验证时返回 503。[登记服务并验证代理调用](../api/README.zh.md) · [NyxID 签发实现](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/identity_service.rs)

部署也有所有者。chrono-cd 应用可以归个人或组织所有。GitHub Actions 使用范围受限的部署凭据更新镜像，该凭据保存在 GitHub 部署环境中。OAuth 客户端 ID、Agent Key ID、服务连接 ID 和部署所有者 ID 分别标识不同对象。[部署自己的应用](../infra/chrono-cd/README.zh.md) · [限制部署凭据权限](../infra/chrono-cd/credentials.zh.md)

### 业务需要关联两种身份时

模板将私有页面工具绑定到身份匹配的浏览器用户。新增受保护的工具时，要明确操作需要哪个用户、哪把 Key 和哪类权限。

1. 在服务端验证浏览器会话，通过可信签发方和 `sub` 标识用户。向 NyxID 核验 Agent Key，读取 SDK 的 `ownerType` 和 `ownerId`（对应 NyxID 的 `owner_type` 和 `owner_id`）、标识父 Agent Key 的 `keyId`、标识子凭据的 `credentialId`，并核对有效期和实际可访问服务。旧版响应可能省略 `ownerType`，依赖所有者类型的绑定应等到类型得到核验后才生效。显示名称和邮箱用于展示。[SDK 身份字段](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/919e98cbe38bfa83a87e306e597743c5c0c362e8/src/agent-identity.ts)
2. 个人绑定要求所有者类型为 `personal`，所有者 ID 与同一 NyxID 实例中已核验的浏览器主体一致。登记挂件工具时，读取 SDK 已核验的 `widget.access?.ownerType` 和 `widget.access?.ownerId`。挂件支持用 `data-owner-id` 绑定个人，并用 `data-catalog-services` 指定必需的目录服务。连接前设置目标身份，切换账户或工作区时重新创建挂件。后端须独立核验每项受保护操作的授权。
3. 组织 Key 要核对组织 ID、用户目前的成员身份及访问目标资源所需的角色。批准这把 Key 的人、拥有它的组织和浏览器用户可以是不同主体。同时核对服务、操作及资源权限。身份、成员资格或范围无法确认时，拒绝受保护操作。
4. 分别验证个人账户不匹配、组织成员权限不足、子凭据已撤销、浏览器会话已到期和其他标签页切换账户。绑定失败后，受保护的操作应不可用。界面应提示用户更换哪个账户或连接，以及断开时会撤销哪项访问权。[NyxID Agent Key 登录实现](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/auth_agent_key_login_service.rs)

</details>

<details>
<summary>运行时架构、存储选型与扩容</summary>

### 运行时架构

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

每个 API 进程用一个 Kameo `ReplayGuard` 为所有用户判重。签发方、受众及服务 ID 相同的副本共享同一条事件流。actor 等事件存储按预期版本确认持久化后，才更新内存并接受断言。各副本合计最多记录 10,000 个未过期的断言编号，一个用户用三份新断言发起请求会占三条。进程重启时先读最近的快照，再重放后续事件。 [快照与日志清理](../api/README.zh.md#断言状态恢复)

### 业务选型与自动扩容

先选**哪一步完成后可以向调用方返回成功**，再选事件存放位置和读侧索引。每行是一套可直接采用的组合。

| 业务场景 | 写入路径 | 成功时刻 | 崩溃恢复与一致性 | 查询路径 | 扩容单位 |
| --- | --- | --- | --- | --- | --- |
| 评论、账户设置、普通表单 | 直接条件更新 MongoDB | 数据库确认写入 | 按文档原子更新，按配置的写关注恢复 | MongoDB 复合索引 | 无状态 API 副本 |
| 临时房间、单局辅助状态 | `Entity::memory()` | 内存状态更新完成 | 重启清空；同一实体由单个进程处理 | actor 内存 | 按房间或会话分配所有者 |
| 单写者处理的有序更新 | `Entity::write_behind` 或 `write_behind_with_queue` + MongoDB 或 Redis 事件库 | 选定的队列已确认入队 | 各队列的恢复语义见下表，`flush()` 等待事件写入与消费确认 | 所有者内存或持久化投影 | 按独立业务流分片 |
| 订单状态、一次性断言 | `Entity::open` + MongoDB | 预期版本追加已持久化，内存已更新 | 跨副本版本竞争时重新求值，可从快照与尾部恢复 | 权威状态或 MongoDB 索引 | 独立订单、租户或服务流 |
| 有顺序要求且选用 Redis 日志 | `Entity::open` + Redis Streams | 预期版本追加并取得配置的刷盘确认，内存已更新 | 快照存 MongoDB；故障切换要提升含已确认写入的副本 | 权威状态或独立读模型 | 多流并行，同一流保持有序 |
| 可延迟的筛选、排序、分页 | 任一持久化事件组合 + `MongoProjection` | 写侧按所选模式确认，投影稍后可见 | 按版本更新查询文档，任务可重试和重建 | MongoDB 复合索引 | 独立读服务与投影消费者 |
| 分词、相关性排序、多维聚合 | 任一持久化事件组合 + `ElasticsearchProjection` | 写侧按所选模式确认，索引刷新后可搜索 | 外部版本阻止迟到任务覆盖新文档 | Elasticsearch 索引 | 搜索节点、索引分片和投影消费者 |

每条异步写回流由一个写者负责。队列和 EventStore 独立选择，例如队列用 Redis Streams，事件用 MongoDB，快照也用 MongoDB。纯内存 actor 和持久化优先模式直接调用原有入口。模板的 ReplayGuard 要在多个副本之间确认断言只消费一次，因此使用持久化优先。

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

| 写回队列 | 命令何时返回成功 | 进程退出后怎样恢复 |
| --- | --- | --- |
| 有界内存（默认） | 内存状态已更新，事件已入队 | 从 EventStore 恢复已写入的前缀，内存中待写的事件会丢失。适合可重建的计数。 |
| Redis Streams | 入队的 XADD 已获本机及配置副本的 AOF 刷盘确认 | 新写者读取同一专属 stream。事件库确认追加后才 XDEL。故障切换须提升含已确认写入的副本。 |
| Kafka（可选 feature） | 幂等生产者收到 `acks=all` 确认 | 每条流独占一个有序分区，新写者复用消费组。事件库确认追加后才提交 offset。按耐久性要求配置复制因子和最少同步副本，关闭日志压缩，保留期及容量须覆盖最长停机与积压。 |

三种 actor 模式共用 `execute`。异步写回在队列满时拒绝新命令，等待容量之外最多还有一条事件正在写入。重启时先恢复快照与日志，再依次核对并处理待确认事件，完成后才接新命令。切换队列前，停接新命令，等旧写者 `flush()` 成功并退出，再交接同一条流。若入队或追加结果未知，先用原队列恢复。

运行订单示例时，设定 `ORDER_WRITE_MODE=write_behind`，再通过 `WRITE_QUEUE_PROVIDER` 选择 `memory`（默认）、`redis` 或 `kafka`。Redis 和 Kafka 各用自己的连接配置。选用 Kafka 时开启同名 Cargo feature。[连接配置和运行示例](https://github.com/ChronoAIProject/chrono-kameo-es/tree/v0.3.0#执行一条命令)

**普通读写用 MongoDB。** 讨论、评论和 OAuth 授权只需要当前状态。模板直接按文档检查权限，公开讨论列表用 `visibility` 和 `_id` 的复合索引做游标分页。流量增加时，负载均衡可把请求分给多个 API 副本，同时要核对查询计划、连接数和数据库容量。

**需要命令顺序或历史恢复时用 Kameo 事件溯源。** ReplayGuard 记录已经消费的一次性断言。订单系统可以每个订单一条流，不同订单交给不同 worker 并行处理。同一条热点流的写入仍要串行。模板的 ReplayGuard 按签发方、受众和服务共享流，单纯增加 API 副本无法提高这条流的写入上限。

**读写分离时按查询选择投影。** 投影 worker 按流 ID 从快照和后续事件恢复状态，再写入带版本的查询文档。按状态筛选、排序、游标分页可用 MongoDB 投影及复合索引。分词、相关性排序和搜索聚合可用 Elasticsearch。两种实现都能重试并防止旧版本覆盖新版本。业务队列负责投递、重试及遗漏流的对账。权限和要求立即看到刚提交写入的判断，直接读取权威状态。

**自动扩缩容由部署平台执行。** Kubernetes 配置了资源请求和 Metrics API 后，可以用 HPA 按 CPU 扩缩 API 副本。投影 worker 可以按队列积压量或最旧任务等待时间扩缩。副本上限要计入数据库连接预算。模板当前所在的 chrono-cd 租户环境使用固定副本数；平台内部环境支持 `autoscaling: {min_replicas, max_replicas, cpu_utilization}`。本项目尚未测量生产吞吐或自动扩容阈值。

存储、快照及两种投影实现都在独立 Rust 库中。模板显式编写业务命令、事件和状态转换。[独立库和可运行的 Kameo 订单示例](https://github.com/ChronoAIProject/chrono-kameo-es)

</details>

[English](identity.md) · [模板快速入门](../README.zh.md)
