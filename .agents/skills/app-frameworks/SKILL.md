---
name: app-frameworks
description: 为 Chrono App Template 应用设计和接入网页、Rust API、缓存、可恢复状态或定时任务时使用。指导比较 MongoDB、Redis 与 Kameo 方案，并验证生产业务判断。
---

# 在模板中接入应用功能

先从宿主 SPEC 找到触发方、读取方和实际承诺。确定允许陈旧多久、应答后哪些信息必须经得起重启、哪些请求消耗外部配额。按这些要求对照已有路径与可行方案，用同一负载的调用数、延迟和恢复结果说明选择。缺少测量时标明待验证的假设。从宿主的 `api/Cargo.lock` 和 `web/package-lock.json` 核对所选版本。

| 产品需要 | 接入位置与职责 |
| --- | --- |
| 网页交互与展示 | 现有 `web/src/` 使用 React、TypeScript 和 Vite。新增或修改的交互逻辑用 Rust 编写，数据仍从 HTTP API 读取。页面卸载时释放计时器和订阅。 |
| HTTP 或共享服务 | 在 `api/src/main.rs` 将业务 Axum 路由挂到现有路由树。Summer 通过 `add_component` 登记共享实例，`summer-web` 装配路由。沿用现有身份校验、HTTP 状态和 OpenAPI 登记。 |
| 页面需要及时收到 actor 的计算结果 | 参考 `api/src/presence.rs` 和开发者架构页。通过现有 Summer/Axum 路由升级 WebSocket，actor 用 Tokio `watch` 发布最近完整快照。重连先取当前值，离页释放订阅。 |
| 查询与保存 | 从共享 `Application` 复用 MongoDB 连接。列表和统计在数据库里过滤、聚合和排序。讨论区展示了直接读写文档和有索引的分页。 |
| 命令需要串行、状态有唯一写者 | 用 Kameo actor 接收业务消息。调用者需要确认计算已完成时等待消息回复。模板中的 `api/src/replay.rs` 展示了 actor 的接入；业务需要持久历史与重放时再用事件存储。 |
| 自有状态按时刷新 | 常驻 actor 持有快照、时钟和刷新规则，用一次延时自消息预约下一次工作。HTTP 向该 actor 读取快照。 |
| 独立业务日程 | 需要独立于某个 actor 的定时作业时，可用 Summer 装配 `summer-job`，由服务进程管理其生命周期。 |

数据恢复、MongoDB 索引和 Elasticsearch 全文检索的适用范围见模板架构指南。[架构与数据](../../../docs/architecture.zh.md)

## 缓存与可恢复状态

- 可从权威源重新读取且允许短暂陈旧的数据，先比较直接查询和已有 Redis 缓存。对固定版本的内容，键包含资源、版本与必要的访问范围，先校验调用者权限。写入时原子设置过期时间，读取不续期，到期由 Redis 自动清除。用冷读、热读、过期、Redis 掉线后的实际回源次数核对收益。
- 应答后仍须处理的回调、外部写入和补查工作，先比较 MongoDB 条件更新与持久化优先的事件流。单个文档能保存进度时，记录业务对象、已核验版本及下次到期时间，按同一版本认领和提交。若需求包括逐命令回放或从快照重建历史，比较事件追加、快照、投影的成本。仅当可接受应答后的丢失窗口时，考虑内存或异步写回队列。
- 单进程内合并重复读取或串行更新可用已有 Kameo actor。多副本都可能收到同一事件时，再比较 MongoDB 条件认领和共享日志的版本冲突处理。以重复、乱序、漏投、重启和接管时的实际外部请求及最终状态验收。

模板当前锁定 chrono-kameo-es v0.5.1。`order` 演示内存、异步写回、持久化优先和可重建的 MongoDB 投影；`order_cluster` 演示三个节点在共享 MongoDB 日志上的激活和恢复。下游版本变化时，从自己的锁文件找到对应提交，再核对示例及其应答时刻。Redis Streams 在这些示例中可作为日志或队列，业务缓存的过期策略要按调用方需求单独选择。[订单示例](https://github.com/ChronoAIProject/chrono-kameo-es/blob/3aff54898c949289df2624ac531b21a242eb3276/examples/order.rs) · [集群示例](https://github.com/ChronoAIProject/chrono-kameo-es/blob/3aff54898c949289df2624ac531b21a242eb3276/examples/order_cluster.rs)

## 把 SPEC 的判断落到生产代码

为每项 Rust 业务判断找出 HTTP、actor 或恢复任务实际调用的生产函数，把 SPEC 允许的结果和边界写入该函数的 Verus 后置条件。例如，若旧审核结果只有在仓库、候选版本和检查身份全部匹配时才能复用，契约须分别表达这些必要条件；JSON 解码层把观察值交给有契约的函数。将函数纳入已登记的证明根，用项目严格 Verus 操作验证，并记录生产函数名、操作与结果。用行为测试另外核对外部 I/O，例如重启后从 Mongo 找回待办、陈旧事件引发零次外部写入，或缓存到期后的首次 GET 确实回源。[Rust 业务验证](../../../.chrono-harness/USAGE.zh.md#rust-verus)

## 每十分钟更新一次的服务端榜单

1. **启动。** 在服务启动时创建常驻 Kameo actor，交给它 MongoDB 读入口、时钟和业务刷新间隔。actor 在启动时给自己发第一条无参数 `Refresh`。Axum GET 通过读消息获取 actor 持有的最近成功快照和时间。明确冷启动时尚无快照的响应。
2. **刷新。** actor 处理 `Refresh` 时读取自己的时钟，按 UTC 十分钟窗口判断是否到期。到期时聚合数据，成功后一起替换快照和时间。失败时保留上一次成功结果。完成本次处理后，根据当前时间计算下一个边界，再预约一条延时自消息；这样计算耗时不会累积成刷新偏移。Kameo 0.22.2 的 `actor_ref.tell(Refresh).send_after(delay)` 返回可管理的任务句柄。actor 保持一个待发的预约，关闭时取消和收取该任务，等待已受理的工作结束。
3. **验收。** 用可控时钟验证启动、窗口内重复消息、跨界更新、失败后的下一次恢复及关闭。运行生产入口时，关闭页面，在相邻窗口之间更改输入，整个窗口保持无人访问。用后台完成记录核对发布时间；此后首次 GET 应看到已经完成的更新。每个 API 副本各有自己的 actor。业务确实要求跨副本一致或全站唯一执行时，再设计共享快照或写入协调。

## 有独立业务日程时接入 Summer

模板用 Summer 0.7.2 的 `build()` 装配组件，通过 `summer_web::finalize_router` 取得路由，由 `main` 调用 `axum::serve`。这条路径将调度器的启动和停止交给 `main`。`AppBuilder::run()` 会执行已登记的 scheduler 回调，适合由 Summer 管理整个服务的应用。[Summer 生命周期](https://docs.rs/summer/0.7.2/summer/app/struct.AppBuilder.html) · [WebPlugin](https://docs.rs/summer-web/0.7.3/summer_web/struct.WebPlugin.html)

保留模板的 Axum 监听方式时，在同一 Summer builder 登记 `summer_job::JobPlugin`，构建后通过 `get_expect_component::<summer_job::JobScheduler>()` 取得调度器。使用 `add(job).await` 登记独立作业并调用 `start().await`，服务关闭时调用 `shutdown().await` 并等待已受理的工作。若作业需要唤醒 actor，回调只投递事件，actor 根据自己的时钟和状态决定是否刷新。按产品要求选择时区，`summer-job` 0.7.1 的 `Job::cron` 使用本地时区，`tokio-cron-scheduler` 0.15.1 的 `Job::new_async` 使用 UTC。[JobPlugin](https://docs.rs/summer-job/0.7.1/summer_job/struct.JobPlugin.html) · [异步 cron 任务](https://docs.rs/crate/tokio-cron-scheduler/0.15.1/source/src/job/mod.rs)
