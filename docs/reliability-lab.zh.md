# 在本机验证应用恢复和容量

[English](reliability-lab.md) · **简体中文** · [产品验收标准](../spec/catalog.zh.md)

模板维护者可以在同一候选版本上复现服务中断，检查请求实际得到了什么响应，以及重启后能否读回原来的写入。这里列的是实验步骤和判据。各次运行的结论见[路线图 #293](https://github.com/ChronoAIProject/chrono-app-template/issues/293) 及下方证据索引。

## 第一次运行

日常开发继续用 `mise run app-dev`、`mise run app-dev check` 和 `mise run app-dev down`。只有显式选择 `lab-` 动作才会进入实验流程。模板更新和正常 API 启动不会创建实验集群、身份或负载。

1. 在 Apple Silicon 的 macOS 上准备 mise、仓库登记的 Rust 1.97.0、Colima、Docker 和 Buildx、OpenSSL 3、jq、curl，以及系统的 lockf、lsof 和 shasum。首次下载工具、依赖和镜像需要网络。
2. 确认有 70 GiB 可用空间，回环端口 `26443` 和 `28443` 空闲。参考主机有 96 GiB 内存。默认虚拟机分配 16 个虚拟 CPU、48 GiB 内存和 60 GiB 数据盘。预留宿主负载程序所需资源，记录同机竞争负载。
3. 在仓库根目录运行下列命令。先提交要验证的代码。构建从当前 Git 提交归档，实验脚本和宿主 Rust 客户端从工作树运行。正式验收时让两者一致。

```sh
mise run app-dev lab-selftest
mise run app-dev lab-up
mise run app-dev lab-steady
```

虚拟机重启时，Kubernetes 可能仍显示上次的 `Ready`。`lab-up` 和 `lab-cluster` 先等待控制节点及三个工作节点各自在同一次容器启动后收到两次租约更新，再检查就绪状态。若 180 秒内没有收齐更新，保留现场并查看节点网络和 k3s 日志。

`lab-selftest` 离线模拟外部命令，检查目标选择、身份材料、网络判据和存储回执。`lab-up` 启动独立集群，构建并导入优化镜像，准备存储、合成讨论、身份服务、应用和自动扩缩，检查两个账号并建立负载会话。`lab-steady` 默认计划 480 次操作。查看它打印的结果目录，核对 `stage`、`discussion` 和最终 `result`。到此只做了一轮短测。

完成所选实验后运行下列命令。它停止此 Colima 实例，保留数据盘和身份材料。

```sh
mise run app-dev lab-down
```

## 隔离边界和凭据

```text
宿主 Rust 客户端 -> 127.0.0.1:28443 -> Traefik
    |                                    |-- app.test -> Web / HAProxy -> API
    |                                    |                              |-- chrono_app / MongoDB
    |                                    |                              +-- Redis / 一次性领取
    |                                    +-- nyxid.test -> 实验 NyxID -> nyxid 库
    +-> 计划、响应、私有讨论回读 -> 每段判定
专用 kubeconfig -> 127.0.0.1:26443 -> 控制节点和三个工作节点
```

- 运行锁和状态位于 Git 公共目录下的 `chrono-app/reliability/`，同一仓库的工作树共享它。除离线自检外，每个动作都尝试独占 `run.lock`。锁被占用时保留正在执行的任务。日常 Compose 使用独立状态。
- [集群入口](../infra/local/lab/lab.sh) 校验 k3d 5.9.0、kubectl 1.35.0 的 SHA-256，并核对状态目录归属、专用 Docker 套接字、上下文 `k3d-chrono-app-lab`、命名空间 UID 和 `lab=chrono-app` 标签。Colima 配置、集群和命名空间均名为 `chrono-app-lab`。不切换默认 Docker 或 Kubernetes 上下文，不挂载宿主目录。
- HTTPS 客户端将 `app.test` 和 `nyxid.test` 固定解析到回环地址，只信任实验 CA。API 实验镜像使用 `lab-ca`。无需修改系统钥匙串或 hosts。首次初始化要求实验身份库为空且没有旧材料。仅在新建的隔离服务中创建两个合成账号，禁止导入其他环境的凭据。
- CA 私钥保留在宿主的 `identity/`。站点证书有效期 7 天。运行 `lab-identity` 更换站点证书后，再运行 `lab-identity-check` 和 `lab-session`。会话更新要求同一账号和新 Cookie。不要打印或上传 `session.json`、私钥、账号文件、环境配置、kubeconfig、数据库备份或原始日志。

## 按变更选择实验

下表每个动作都接在 `mise run app-dev` 后面，逐个执行。恢复中断的部署时，按第一张表的顺序，从受影响的步骤继续。单独构建不会更新正在运行的副本。

| 动作 | 需要核对的结果 |
| --- | --- |
| `lab-cluster` | 一个控制节点和三个工作节点就绪，指标服务可用，命名空间归属正确。 |
| `lab-build` | 从固定提交构建 API 和 Web，导入专用集群，保存 `images.json` 中的提交、镜像标签和配置摘要。 |
| `lab-storage` | MongoDB 三成员副本集和 Redis、Sentinel 及写入路由可用。 |
| `lab-seed` | 在 `chrono_app.discussionThreads` 中准备 10,000 条带 `labFixture=threads-v1` 的合成公开讨论。已有完整样本时复用，部分导入时保留现场。最新记录为 `Lab thread 10000`，ID 为 `000000000000000000002710`。 |
| `lab-identity` | 核对已有密钥或初始化新身份，部署本地 NyxID、应用、入口和扩缩控制器。 |
| `lab-identity-check` | 错误 CA 和域名被拒。账号一创建私有讨论，各就绪 API 副本均能读回原结果，账号二收到 404。删除返回 204，账号一登出后账号二仍有效。 |
| `lab-session` | 为第二个合成账号生成负载会话。 |

| 动作 | 输入和验收点 |
| --- | --- |
| `lab-contracts` | 临时 Pod 内的独立 MongoDB 和无副本 Redis 通过回环端口转发供契约用例使用。逐项检查单次领取、缺少副本落盘确认、签名、Summer 客户端共享、发货标签受理、消费者中断、打印凭证恢复、在途 ACK 失败、阻塞读失败和 32 条积压的最终对账。每个筛选出的测试必须实际运行。 |
| `lab-storage-check` | 写入一笔带唯一索引的多数派日志确认记录。MongoDB 换主后回读，并把备份还原到空实例复核记录和索引。Redis 在 2 秒内确认本机和至少一个副本的 AOF 落盘，暂停旧主 20 秒后验证角色互换及同键重复领取被拒。 |
| `lab-steady` | 每秒 16 次，30 秒。检查完整业务组合和写入回执。 |
| `lab-step` | 每秒 32、64、128 次，各 30 秒。对照每段实发、有效吞吐与尾延迟。 |
| `lab-spike` | 每秒 64、256、64 次，各 20 秒。核对峰值和回落后的错误与漏发。 |
| `lab-soak` | 每秒 16 次，连续 28,800 秒，默认共 460,800 次。每 5 分钟采集资源并更新原账号会话。 |
| `lab-fault`、`lab-rollout` | 每秒 32 次，60 秒。首个正常窗口后分别替换一个 API Pod 或滚动全部 API，核对旧 UID 退出和新副本就绪。 |
| `lab-migration` | 每秒 32 次，60 秒。只在隔离库的 10,000 条合成空评论讨论上移除派生字段 `commentCount`。替换一个 API Pod 后，由实验脚本按评论数组长度回填，并确认全部恢复为 0。生产 API 启动时不执行此改写。 |
| `lab-websocket` | 12 个订阅，120 秒。所有订阅就绪后滚动 API。逐连接核对重启关闭码 1012、重新连接和有效的当前连接数快照。每条连接最多尝试重连 3 次。连接数属于当前副本，重连后可以变化。 |
| `lab-network` | 临时探针依次施加 300 毫秒延迟、连接重置、CPU 限流、限流与延迟组合。核对注入输出、响应或限流计数。每次撤销后连续三次各在 1 秒内读回指定公开记录。 |
| `lab-overload` | 隔离 API 的 MongoDB 池上限为 8。向该副本并发发送 16 个读请求，核对在途健康请求及延迟。再分别验证 3 秒后端延迟下的 1 秒客户端截止和断开存储代理后的 `503 database_unavailable`。恢复后连续三次各在 1 秒内回读。 |
| `lab-node` | 每秒 16 次，120 秒。只重启同时承载 API 和 MongoDB 主节点的专用工作节点。核对容器身份和启动时间、存储角色、业务恢复和中断期间错误。 |
| `lab-scale` | 每秒 800 次，150 秒。控制器目标为 CPU 请求量的 60%，API 3–10 个副本，Web 2–10 个副本。记录两者的副本变化，验证 API 就绪数超过 3，停止负载后恢复为 3。 |

四种负载支持 `LAB_RPS` 和 `LAB_SECONDS`。前者是每秒基础速率（1–5000），后者是每段秒数（1–86400）。阶梯按基础速率的 1、2、4 倍运行，尖峰按 1、4、1 倍运行。固定故障动作有各自的参数。以下命令只演练耐久路径的首分钟。

```sh
LAB_RPS=16 LAB_SECONDS=60 mise run app-dev lab-soak
```

**完整耐久验收**要清除这两个覆盖值，确保供电、磁盘和同一账号会话可持续使用，连续跑完默认 8 小时。检查每个负载窗口、会话更新、资源样本、最终对账和退出码。缩短、拼接或中断的运行单独记录。完整路线图还要求分别验证表中的存储、契约、故障和扩缩动作。

## 只验证契约

单独复验领取、签名、客户端共享和发货恢复时，只需启动专属集群。以下步骤使用[临时存储 Pod](../infra/local/lab/contracts.yaml)，无需部署站点、创建身份或建立负载会话。

```sh
mise run app-dev lab-selftest
mise run app-dev lab-cluster
mise run app-dev lab-contracts
mise run app-dev lab-down
```

离线自检模拟 Git 来源错误、检出版本不符、超时、测试失败和筛选为空。集群实验使用实际的回环端口与存储。

创建 Pod 前，[lab-contracts](../infra/local/lab/contracts.sh) 对 [API 清单](../api/Cargo.toml) 运行 [cargo metadata --locked](../infra/local/lab/runtime.sh)，核对官方仓 `ChronoAIProject/chrono-app-runtime` 的 Git 地址、完整 `rev`、锁文件和 Cargo 检出提交。API 和库仓的 `summer_jobs` 示例使用各自的锁文件预编译，编译时间不占用断言有效期。在 `prepare.log` 核对版本、提交和编译输出。遇到依赖缺失、已跟踪的源码被修改或版本不符时，实验会停止。恢复配套的清单和锁文件或重新取得指定提交后再试。

在命令打印的 `results/contracts.*` 目录核对 `revision`、`worktree`、`mongo`、`redis`、`authenticated`、`clients` 和 `summer_jobs` 五组 `.log` 与 `.exit`，以及清理后的总退出码 `exit`。每项命令都要退出 0，且指定名称的测试恰好成功一次。发货用例名为 `application_job_recovery`。筛选为空时命令的 `.exit` 可能为 0，整轮实验仍会失败。失败时保留现场。发货编译复用 `.chrono-harness/state/lab-load/cargo`。验收和复盘后清理实验记录时，保留 Cargo 共享的依赖源码。

在 `summer_jobs.log` 中沿发货单 42 的 HTTP 202 回执读到 `Unknown`，再核对恢复后的 `Completed` 和原打印凭据。中断时有 `interrupted pending=1`，接管后应有 `shipment=42 labels=1 pending=0`。检查两条 `ack=failed` 记录，运行中一条还应有 `read_failure=true`。最后核对 `backlog=32 effects=32 pending=0`。本地 Redis 主节点开启追加日志（AOF），没有副本。CI 另提供拒绝写入和未开启 AOF 的两个独立实例。

## 读懂结果

用 `git rev-parse --path-format=absolute --git-common-dir` 定位 Git 公共目录。进入其下的 `chrono-app/reliability/`，以命令打印的本次目录为准。

| 对应事项 | 原件与判据 |
| --- | --- |
| [#294 身份和存储](https://github.com/ChronoAIProject/chrono-app-template/issues/294) | 记录身份检查的状态码及副本数。`storage_*` 含备份、选主、AOF、重复领取和清理结果。`results/contracts.*` 含各测试的日志及退出码。 |
| [#295 负载与对账](https://github.com/ChronoAIProject/chrono-app-template/issues/295) | `results/<模式>.*` 中的 `revision`、`images.json`、`checksum` 标识构建和客户端。按 `results.jsonl` 的 `start`、`window`、`stage`、`discussion`、`result` 核对每段计划、执行和回读，再对照 `exit`。 |
| [#296 故障和恢复](https://github.com/ChronoAIProject/chrono-app-template/issues/296) | 对齐 `trigger`、`observed`、`before`、`after`、`load.jsonl` 和 `timeline`。网络探针另存注入、逐次响应、撤销与清理结果。节点演练还要检查 `listeners`、`restart`、`ingress.log`、`router.log`、`election.log` 和 `recovery.json`。 |

[负载客户端](../infra/local/lab/load/src/main.rs) 按单调时钟安排到达，最多 512 项在途，入队前和实际发送前都检查 25 毫秒迟到预算。每段仅第一个时隙尝试创建一条唯一标题的私有讨论。后续组合覆盖公开配置、健康、讨论列表、指定种子、个人列表、未登录访问被拒和 WebSocket 首帧。每段结束用同一账号翻页查找标题并读取详情，核对唯一记录、ID、内容、归属和可见性。

- `planned` 为计划量，`sent` 为实发量，`unsent` 为差额。`completed` 统计收到响应的操作，`good` 还要求状态和内容符合预期，包括规定的 401。`unknown` 表示未获得可判定响应。报告错误率时保留相应分母。
- `good_rps` 为每秒有效操作数。P50、P95、P99 对实发操作按毫秒向上取整后取最近秩。每 10 秒报告阶段内已完成的窗口，阶段汇总另计最后一段和所有在途结果。
- `first_error` 记录首个错误的路由、类别和可用状态码。`first_miss` 给出从 0 开始的 `slot` 和在途量 `pending`。`wake_lag_ns`、`prepare_ns`、`queue_ns`、`lag_ns` 分别记录唤醒迟到、准备耗时、排队和判定漏发时的总迟到。区间可能重叠，不能相加。
- 客户端退出 0 表示该次请求及适用对账成功，1 表示已观察到错误，2 表示输入或证据不足。外部命令保留自身错误。缺少末尾结果、故障未触发或短跑均不能替代完整验收。

## 失败后恢复和清理

恢复 MongoDB 时，`lab-storage` 和 `lab-up` 会在创建资源前检查 mongo 工作负载、三个数据卷声明和实验根证书的配置。只要其中一项已存在，就沿用原副本集查找主节点。三个进程都能接通也可能没有主节点。首次启动被中断、选主失败或卷报错时，保留原卷、配置和密钥，核对原始备份及副本集状态，再恢复配套数据。不要删除声明或重新初始化旧卷。只有首次创建且直接连接确认尚未配置时才发出一次初始化请求。

1. **保留首个失败。** 核对提交、镜像输入、运行中镜像摘要和副本就绪状态。若构建输入变了，重新构建并按顺序部署和验身份。遇到锁冲突、UID 变化、证书不匹配或身份材料缺失时保留现有状态，核实原归属并从配套备份恢复。不要删锁、改 UID 或用新密钥覆盖原库。
2. **先核对写入。** 客户端的请求及独立回读各有 22 秒期限。响应丢失时，按原账号和阶段标题回读，禁止盲目重发 POST。即使找到一条匹配记录，缺少成功回执仍属未确认。部分导入或回填中断时保留受影响记录，按合成标记和字段检查缺口。`lab-seed` 只核对公开样本数，无法证明派生字段已恢复。确认仍是原来的 10,000 条合成空评论记录后，重新运行 `lab-migration`。它会先补齐中断时缺失的计数，再执行整轮演练。对照 `preflight`、`fixture`、`migration` 和 `restored`。
3. **分开判断中断和恢复。** 节点演练检查结束于第 90、100、110 秒的三个完整窗口，每窗实发至少 144 次且全部有效，并要求写入回读一致。同时保留整轮退出码及中断期错误。四个节点共享一台虚拟机、内核、内存和物理磁盘，容量不能相加。这些数据不能证明跨机房容灾或线上吞吐上限。
4. **核对回收。** 确认负载客户端和转发进程退出。按 Pod UID 检查临时探针、契约和空库恢复实例是否清理，确认临时存储库已删除。网络探针有 240 秒生存上限，Redis 暂停会自动解除。中断后仍要核对实际状态。停止用 `lab-down`，不要把它当成数据擦除操作。
5. **控制留存。** 只共享脱敏的版本、隔离标识、输入、计数、故障时间线、恢复和清理结果。验收及复盘完成后，核对归属、锁和使用方，再清理本次临时报告和备份。负载生成的私有讨论会留在实验库。完整退役时先停止专用实例，确认所有工作树均不再依赖它，按同一实验的范围处理数据盘及匹配的身份材料，保留脱敏摘要和回归用例。
