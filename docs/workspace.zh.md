# 可选工作区模块

[English](workspace.md) · [返回安装指南](../README.zh.md)

在 `app.config.json` 根对象中添加以下 `modules`，保留其余配置。重启 API，让所有副本使用相同配置。每项接受布尔值，省略时默认关闭，未知模块名会导致配置校验失败。导航只展示已部署的模块。直接访问已关闭模块的书签时，页面会提示返回，不会启动该模块。

```json
{
  "modules": {
    "notifications": true,
    "activity": true,
    "connections": true,
    "analytics": false
  }
}
```

## 数据、权限和恢复

| 模块 | 数据来源与使用方式 |
| --- | --- |
| `notifications` 通知中心 | 登录后查看个人话题的最新回复，包含自己的回复。打开话题会标为已读，也能点信封切换。批量操作和计数仅覆盖已加载的通知，最多显示 200 个有回复的话题。可以按需加载更早的话题。 |
| `activity` 活动记录 | 每个可访问的话题一行，显示最近编辑或回复变更的时间。切换至组织时会清空上一空间的表格。失去权限时隐藏数据，提供账户和重试入口。 |
| `connections` 连接管理 | 检查公开健康接口，超时为 8 秒，同时可复查浏览器登录。服务行仅展示部署绑定。请通过账户和身份指引到 NyxID 核对个人 Agent Key 授权。 |
| `analytics` 隐私设置 | 站点配置完整后，用户可以选择是否在本次会话分享模块访问情况和网页性能。仅打开模块不会上报。 |
| `tasks` Agent 任务 | 组织成员可申请[讨论统计](reports.zh.md)，需设置 `NYXID_ORG_ID` 并授权。 |
| `approvals` 需要审批 | 依赖 `tasks`。另一位获准的管理员批准后，申请人方可执行。 |
| `costs` 显示成本详情 | 依赖 `tasks`。分开展示预估用量与完成后的实际用量。 |

前两项通过 `GET /api/v1/threads` 读取，指定预期的浏览器主体。服务端按原空间权限查询，每次按创建顺序返回最多 20 条。启用模块后按需返回 `lastReplyAt`，列表不返回正文。通知在已加载范围内按回复时间排序。活动记录展示当前状态，删除话题后会移除相应记录，不提供永久审计。主动刷新、切回标签页或当前页面发生讨论变更都会重新读取第一批。

已读标记仅包含话题 ID、回复时间和数量。按权限命名空间和主体隔离，保存在当前标签页的会话存储中。回复变更后可再次提醒。存储不可用时只在内存保留。清除标签页会话存储即可移除。不会向服务端写已读回执，也不会跨设备同步。

复用[数据表组件](../web/src/modules/DataTable.tsx)时，传入已授权的行、稳定的行标识、翻译后的列名、搜索字段，以及每列的展示函数和数字或文本排序值。组件先筛选再排序和分页，默认每页 8 条。窄屏可聚焦表格并横向滚动。服务端游标与本地页码独立。只传用户有权查看的字段。

## 可选 PostHog 接入

为测试和生产分别创建项目、分别构建网页。以下均为**公开构建变量**，可供 Vite 读取，也可在 Docker 构建时传递同名参数。每次只提供对应环境的公开采集 Key，严禁填入个人 API Key。变更后重新构建网页。

| 变量 | 测试构建 | 生产构建 |
| --- | --- | --- |
| `VITE_ANALYTICS_ENV` | `qa` | `production` |
| `VITE_POSTHOG_REGION` | `us` 或 `eu` | 生产项目所在区域 |
| `VITE_POSTHOG_QA_ORIGIN`、`VITE_POSTHOG_QA_KEY` | 完整来源如 `https://qa.example.org` 和测试项目 Key | 留空 |
| `VITE_POSTHOG_PRODUCTION_ORIGIN`、`VITE_POSTHOG_PRODUCTION_KEY` | 留空 | 生产 HTTPS 来源和生产项目 Key |

来源包含协议和可选端口，不带路径或末尾斜杠。只有测试环境支持本机回环地址。缺少 Key、区域无效、来源不符、同一构建中两组来源或 Key 重复，或浏览器开启“请勿跟踪”时都不会采集。配置内容安全策略时只放行所选区域的采集地址。

将 `modules.analytics` 设为 `true` 并重启 API。选择「隐私设置 → 本次会话同意」后，主应用在后台上报网页性能。访问通知、动态或连接页还会发出包含模块名的 `workspace_module_viewed`。两类事件均携带环境和本次授权生成的随机编号。禁用人物档案与地理位置解析。请求不带 Cookie、来源页、网址、账户标识、标题、讨论正文、搜索词、任务、凭证或会话录像。接收方仍会收到 IP 等网络信息。上线前请在项目中设置数据保留期与访问权限。撤回同意、切换账户或刷新页面会停止后续上报并丢弃随机编号。撤回无法删除已送达的数据。

### 在 PostHog 查看网页性能

分别用 iOS 和 Android 打开主应用测试站点，同意后点击页面上的按钮，再切到其他应用。在 PostHog 测试项目的近期事件里查找 `web_vital`，核对指标名 `metric_name`、数值 `metric_value`、评级 `metric_rating`、版本 `revision` 和系统类别 `platform`。

[网页性能指标](https://web.dev/articles/vitals)按整次页面加载计算，应用内切换页面不会重新计量。同意后，[采集库](https://github.com/GoogleChrome/web-vitals)可读取浏览器缓存的加载耗时。授权较晚、浏览器缺少相应能力或后台请求中断都可能造成缺失。INP 需要交互，INP 和 CLS 一般在页面切到后台时上报。缺失值不参与统计，实际测得的零值应保留。

每次加载页面只有首次同意会启动性能上报。撤回或切换账号后，当前页面余下的测量结果都会丢弃。再次同意可立即恢复模块访问统计。要重新采集性能，请刷新页面后再同意。

系统类别由浏览器信息推断，可能误判。`other` 包括桌面和未识别系统。用 [PostHog SQL 洞察](https://posthog.com/docs/data-warehouse/sql)比较最近七天的测试数据。每次授权的每项指标只取最新版本，再计算第 75 百分位（p75）。

```sql
SELECT os_family, metric, count() AS samples, quantile(0.75)(latest_value) AS p75
FROM (
    SELECT distinct_id, properties.platform AS os_family, properties.metric_name AS metric,
           argMax(toFloat(properties.metric_value), toInt(properties.revision)) AS latest_value
    FROM events
    WHERE event = 'web_vital' AND properties.environment = 'qa'
      AND timestamp >= now() - INTERVAL 7 DAY
    GROUP BY distinct_id, os_family, metric
)
GROUP BY os_family, metric
ORDER BY os_family, metric
```

p75 的良好参考值为 LCP ≤ 2500 ms、INP ≤ 200 ms、CLS ≤ 0.1（无单位）、FCP ≤ 1800 ms、TTFB ≤ 800 ms。比较时同时看样本数。查看真实用户数据时，请在生产项目单独查询，将环境筛选改为 `properties.environment = 'production'`。

## 验收步骤

1. 省略所有开关，确认导航没有模块且无统计流量。逐一启用，使用测试账号登录并回复个人话题。
2. 在 375 像素下先标一条已读，再批量标记，筛选未读。新增回复后刷新，检查新提醒。在活动页翻页、排序，搜索不存在的标题，用 Tab 聚焦清空按钮后按回车。切换语言复验。
3. 模拟失去组织权限，确认上一空间的记录消失。模拟健康接口失败，恢复后点「重新检查」。
4. 使用拦截请求的测试环境或独立 QA 项目，检查同意前没有请求、同意后的字段严格受限、撤回后没有新请求。把 QA 构建放到生产域名也应保持静默。回退时关闭开关并重新部署所有 API 副本。
