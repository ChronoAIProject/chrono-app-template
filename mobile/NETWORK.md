# 移动端 JSON 请求

在项目里从 `src/http.ts` 导入 `requestJson`。仅传入可信服务的 HTTPS 地址。调用者负责按环境选择地址、校验返回数据和显示本地化错误。请求使用 `credentials: 'omit'`，不会记录 URL、请求内容、原始异常或响应文本。

```ts
import { requestJson } from './src/http'

const owner = new AbortController()
const result = await requestJson('https://example.com/items/count', {
  validate: (value): value is number => typeof value === 'number' && Number.isInteger(value),
  signal: owner.signal,
  timeoutMs: 5000,
  retries: 2,
})
if (result.ok) {
  // result.data has type number
} else if (result.kind !== 'cancelled') {
  // Map result.kind to localized feedback.
}
```

页面离开或同一查询被替换时，调用 `owner.abort()`。停止共享会中断本次发起的所有 PostHog 请求。默认总期限为 10 秒，从进入请求层开始，包含序列化、请求、等待重试、读取响应、解析和校验。同步工作无法中途抢占，结束后会核对剩余时间和取消状态，过期就停止发送或丢弃结果。

调用者可以显式开启 GET 重试，重试次数为 0、1 或 2，默认 0。仅在连接失败或状态码为 408、502、503、504 时按 200 毫秒、400 毫秒退避。收到 Retry-After 时立即把 HTTP 结果交给上层处理。每次尝试使用独立的取消信号，收到错误状态就中断未读的响应体，再决定是否等待重试。

iOS 使用 SDK 55 自带的 `expo/fetch`，Node 使用内置 `fetch`。这些请求用 `redirect: 'manual'`，将 3xx 作为 HTTP 错误返回，不跟随 Location。React Native 的全局 `fetch` 会忽略该选项。测试注入的传输也要遵守重定向、凭据和取消约定。

Android GET 和 POST 共用[本地 Expo 模块](modules/single-post/bridge/src/main/java/expo/modules/singlepost/SinglePostModule.kt)。模块将 POST 正文标为一次性，关闭连接重试、重定向和 Cookie，按剩余总期限和取消信号停止底层请求。OkHttp 即使关闭连接重试也可能自动重发带 `Retry-After: 0` 的 503。GET 没有正文，模块在 OkHttp 决定重发前截住带 Retry-After 的 503 和可能触发换连接的 421，关闭响应并将原状态和等待信息交回请求层。只有请求层决定是否重试。

Android Expo Go 没有该模块，可以离线运行首页和设置，设置不显示分享，调用 GET 或 POST 返回 invalid-request。iOS Expo Go 仍可使用 QA 分享。

| 失败种类 | 建议处理 |
| --- | --- |
| cancelled | 用户已离开或撤回授权，忽略旧结果 |
| timeout、network | 保留草稿，必要时提示手动重试读取。网络错误不能单独证明设备处于离线状态 |
| http | 按 status 区分权限不足、限流和服务故障 |
| invalid-request | 检查超时、重试次数和请求体是否可序列化 |
| invalid-response | 检查 JSON 格式及字段类型，拒绝使用不符合约定的数据 |

POST 传入 `method: 'POST'`、`body` 和 `validate`。POST 永不自动重发。写入超时或中断后，服务端可能已经处理请求，须核对回执后再决定下一步。接口应返回 JSON，空响应会触发 invalid-response。实际用法见 [PostHog QA 上报](src/telemetry.ts)。

在 mobile 目录运行 `node --test src/http.test.ts src/telemetry.test.ts src/environment.test.ts`。测试使用本机临时 HTTP 服务和模拟传输，覆盖 307、308 的实际收件次数、同步及异步超时、授权撤回、重试上限和异常回执，无需真实项目凭据。原生传输还需在两端单独核对回环服务的收件和关闭记录。

## 重建 Android QA 调试包

在已安装锁定依赖的干净 mobile 副本使用 JDK 17 和 Android SDK。保留 modules 目录，改变原生代码或 QA 配置后重新构建。以下是 ARM64 模拟器的隔离验证命令。Gradle 会把公开配置嵌入调试包。手动 Release 测试包保持关闭分享。

```sh
export APP_VARIANT=qa EXPO_NO_DOTENV=1 EXPO_NO_TELEMETRY=1
export EXPO_PUBLIC_ANALYTICS_ENV=qa EXPO_PUBLIC_POSTHOG_REGION=us
export EXPO_PUBLIC_POSTHOG_QA_KEY=phc_mockLocal_only
pnpm exec expo prebuild --platform android --no-install
(cd android && ./gradlew --no-daemon -PreactNativeArchitectures=arm64-v8a \
  -PreactNativeDevServerPort=8172 :single-post:testDebugUnitTest :app:assembleDebug)
```

JVM 回归用回环服务检查 307、308、408 和带零秒等待的 503 各只收到一次原 POST，单次 GET 不会消耗下一条回复。设备验证时先在隔离副本将 telemetry.ts 的 endpoint 固定到本机测试接收器，确认没有真实上报路径，再用专属设备的 adb reverse 映射该端口和 8172。启动同一副本的 `pnpm exec expo start --localhost --port 8172`，用标识和调试签名核验过的 `android/app/build/outputs/apk/debug/app-debug.apk` 执行 [QA 流程](.maestro/qa.yaml) 和 [刷新流程](.maestro/qa-refresh.yaml)。APP_ID 取 QA 包名。

另用本机服务记录完整收件、原状态和连接关闭时间。GET 禁用重试时先回 408 或带零秒等待的 503，再备一条 200，预期只收到一次请求并返回首个错误。启用两次重试后，持续 408 应在约 0、200、600 毫秒收到三次，第二次改回 200 则终止。带 Retry-After 的 503 始终只发一次。再核对慢回复、总期限和撤回后无新请求。结束后只清理专属设备和本次端口。
