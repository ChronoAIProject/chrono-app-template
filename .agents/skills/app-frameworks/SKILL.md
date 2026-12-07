---
name: app-frameworks
description: 在 Chrono App Template 应用中选择并接入网页、Rust API、后台定时任务或串行状态更新时使用。涵盖 Summer 的服务生命周期、Kameo actor 和 MongoDB 读写。
---

# 在模板中接入应用功能

先确定谁触发工作、谁持有状态、读者需要看到多新的结果。从宿主的 `api/Cargo.lock` 和 `web/package-lock.json` 核对所选版本，再选择已有入口。

| 产品需要 | 接入位置与职责 |
| --- | --- |
| 网页交互与展示 | 在 `web/src/` 的 React 页面读取 HTTP API。TypeScript 描述响应与页面状态，Vite 负责开发服务和生产打包。页面刷新计时器随页面卸载清理。 |
| HTTP 或共享服务 | 在 `api/src/main.rs` 将业务 Axum 路由挂到现有路由树。Summer 通过 `add_component` 登记共享实例，`summer-web` 装配路由。沿用现有身份校验、HTTP 状态和 OpenAPI 登记。 |
| 查询与保存 | 从共享 `Application` 复用 MongoDB 连接。列表和统计在数据库里过滤、聚合和排序。讨论区展示了直接读写文档和有索引的分页。 |
| 命令需要串行、状态有唯一写者 | 用 Kameo actor 接收业务消息。调用者需要确认计算已完成时等待消息回复。模板中的 `api/src/replay.rs` 展示了 actor 的接入；业务需要持久历史与重放时再用事件存储。 |
| 后台任务按时执行 | 在 Tokio 服务进程的启动入口安装并启动调度器。使用 Summer 装配时可按需引入 `summer-job`。生产进程持有任务直到服务关闭。 |

数据恢复、MongoDB 索引和 Elasticsearch 全文检索的适用范围见模板架构指南。[架构与数据](../../../docs/architecture.zh.md)

## 每十分钟更新一次的服务端榜单

1. **定义结果。** 指明数据来源、计分规则、同分顺序和时间窗。确认重启后可重新计算，或需从持久化快照恢复。读接口返回最近一次成功发布的数据与时间。
2. **选择调度的所有者。** 模板用 Summer 0.7.2 的 `build()` 装配组件，再由 `summer_web::finalize_router` 取得路由，`main` 调用 `axum::serve`。这条路径将定时任务的启动和停止交给 `main`。`AppBuilder::run()` 才会执行已登记的 scheduler 回调。采用 Summer 托管整个服务时，由 `run()` 启动 WebPlugin 和 JobPlugin；每个监听器和调度器各有一个所有者。[Summer 生命周期](https://docs.rs/summer/0.7.2/summer/app/struct.AppBuilder.html) · [WebPlugin](https://docs.rs/summer-web/0.7.3/summer_web/struct.WebPlugin.html)
3. **接入现有服务。** 保留模板的 Axum 监听方式时，给同一 Summer builder 登记 `summer_job::JobPlugin`。构建后从组件注册表 `get_expect_component::<summer_job::JobScheduler>()` 取得插件的调度器。用 `add(job).await` 登记任务，再调用 `start().await`。UTC 每十分钟整点的六字段表达式是 `0 */10 * * * *`。兼容组合中 `summer-job` 0.7.1 的 `Job::cron` 使用本地时区，`tokio-cron-scheduler` 0.15.1 的 `Job::new_async` 使用 UTC。按实际时区要求构造 job，传播启动错误。[JobPlugin](https://docs.rs/summer-job/0.7.1/summer_job/struct.JobPlugin.html) · [异步 cron 任务](https://docs.rs/crate/tokio-cron-scheduler/0.15.1/source/src/job/mod.rs)
4. **发布与收尾。** 服务启动和定时回调都向同一 actor 发刷新消息。actor 读取 MongoDB，在计算成功后一起发布计数和时间。HTTP GET 只读已发布快照。约定冷启动和失败时的响应，保留仍可用的上次结果。关闭时停止新调度，调用 `shutdown().await`，等待已经接手的工作和 actor 结束。每个 API 副本都有自己的进程；当需求明确要求全站唯一执行或跨副本同一快照时，再选择共享写入者或按版本发布的共享存储。
5. **验证无人访问的窗口。** 启动生产入口，让后台先生成快照。在两个相邻窗口之间写入一条会改变结果的数据，保持页面关闭并让榜单接口无人调用。用后台完成记录确认该窗口已经发布；随后首次 GET 应读到新的计数与发布时间。用可控时间另测重复触发、失败保留和下一次成功恢复，页面测试只验证读数与展示。
