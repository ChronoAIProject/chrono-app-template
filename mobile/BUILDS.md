# 原生测试包 · Native QA packages

## 中文

生成的独立项目已包含 Maestro 脚本和用例。要使用 GitHub Actions，请将项目放在仓库的 `mobile/` 目录，并将模板的 `.github/workflows/native-test-builds.yml` 复制到仓库根目录下的同一路径。

工作流合入默认分支后，进入 GitHub Actions → Native QA packages → Run workflow。选择已审阅且含工作流的分支或标签，再选择 android（默认）、ios 或 both。公开仓库使用这两种标准运行器的计算时间免费。私有仓库请先核对 Actions 额度。

- 每个平台单独生成一个保留 3 天的下载包。确认运行成功，在 Bash 中设置 `REPO`（所有者/仓库）、`RUN_ID`（运行网址中的数字）、`EXPECTED_SHA`（已审阅的完整提交 SHA）、`ATTEMPT`（制品名末尾的运行次数，首次为 1）。从该平台的作业摘要复制 APK 或 ZIP 的 64 位十六进制摘要到 `PACKAGE_SHA256`。
- 构建使用 APP_VARIANT=qa，包名追加 `.qa`，URL scheme 追加 `-qa`。仅有静态配置时临时修改运行器中的 app.json。默认包名是 `com.example.chronomobile.qa`，改过品牌的项目需替换下文命令中的包名。
- 两端都构建内嵌 JS 的 Release 版本，无需 Metro。没有启用 PostHog、上传商店、生产签名或 EAS。Android 使用 Expo 生成工程的公开调试签名，仅限受控测试设备。iOS 只提供 Apple Silicon 模拟器应用，无法安装到实体 iPhone 或通过 TestFlight 分发。

勾选 `run_maestro` 可在构建后自动回归，默认关闭。此选项会增加所选平台的运行时间。工作流重新核对同次构建的提交和校验和，将上传的 APK 或解压后的 .app 安装到专用模拟器。每次重新启动应用后，分别测试品牌首页、设置导航和语言切换。流程不会开启分享。用例失败会使作业失败，已经生成的 JUnit 报告和截图随提交号、校验和保存在 `native-ui-平台-提交-重跑次数` 中 3 天。若在安装或启动阶段失败，请查看该步骤的日志。

使用已登录的 GitHub CLI。用 `adb devices -l` 或 `xcrun simctl list devices booted` 找到专用测试设备，设置 `ANDROID_ID` 或 `IOS_ID`。整段执行对应平台的命令。它会下载到新的临时目录，下载、提交或校验和检查失败时会在安装前停止。不要单独运行安装行。Android 安装到同一 QA 包名会更新已有测试应用。如果现有签名不匹配，请换一个专用测试设备，避免误删数据。

## English

The generated project includes the Maestro script and flows. To use GitHub Actions, place the project in `mobile/` and copy the template's `.github/workflows/native-test-builds.yml` to the same path from your repository root.

After the workflow reaches the default branch, open **Actions → Native QA packages → Run workflow**. Choose a reviewed ref containing the workflow, then select android (default), ios or both. Both standard runners have free compute on public repositories. Check your Actions allowance for private repositories.

Each platform uploads a separate artifact for three days. From a successful run, set these Bash variables. Use `REPO` for owner/repository, `RUN_ID` for the number in the run URL, `EXPECTED_SHA` for the full reviewed commit SHA and `ATTEMPT` for the final number in the artifact name (initially 1). Copy the 64 hexadecimal digits for the APK or ZIP from that platform's job summary into `PACKAGE_SHA256`.

The workflow sets APP_VARIANT=qa, adds `.qa` to the application IDs and `-qa` to the scheme, and verifies the resulting IDs. Static projects receive these changes on the runner only. Substitute your QA identifier below if you changed the defaults. Both Release builds embed JS and run without Metro. No PostHog collection, EAS, production credentials, or store publication. The APK uses the generated Expo project's public debug key. Use dedicated devices. The app archive is for Apple Silicon iOS simulators only. It cannot be installed on an iPhone or distributed via TestFlight.

Select `run_maestro` for an optional UI check. This adds runner time for the selected platforms. The job rechecks the commit and checksums, then installs the same APK or extracted .app on a dedicated simulator. Each flow starts with a fresh launch. Home, settings navigation and language switching all run with sharing off. A failed flow fails the job. Available JUnit reports and screenshots are retained alongside the revision and checksums in `native-ui-<platform>-<sha>-<attempt>` for three days. For installation or launch failures, check the step log.

Use an authenticated GitHub CLI. Set `ANDROID_ID` from `adb devices -l` or `IOS_ID` from `xcrun simctl list devices booted`. Run the entire block for your platform. It downloads to a fresh temporary directory and stops before installation if the download, revision or checksum check fails. Never run the install line alone. Installing over an existing QA package updates it. If the signing key differs, use another dedicated device to avoid losing data.

### Android

```sh
(
  set -eu
  dir=$(mktemp -d)
  trap 'rm -rf -- "$dir"' EXIT
  cd "$dir"
  gh run download "${RUN_ID:?}" -R "${REPO:?}" -n "native-qa-android-${EXPECTED_SHA:?}-${ATTEMPT:?}"
  test "$(cat REVISION)" = "$EXPECTED_SHA"
  shasum -a 256 mobile-qa.apk REVISION > actual
  cmp actual SHA256SUMS
  test "$(head -n 1 actual)" = "${PACKAGE_SHA256:?}  mobile-qa.apk"
  adb -s "${ANDROID_ID:?}" install -r mobile-qa.apk
  adb -s "$ANDROID_ID" shell am start -n com.example.chronomobile.qa/.MainActivity
)
```

### iOS Simulator

```sh
(
  set -eu
  dir=$(mktemp -d)
  trap 'rm -rf -- "$dir"' EXIT
  cd "$dir"
  gh run download "${RUN_ID:?}" -R "${REPO:?}" -n "native-qa-ios-${EXPECTED_SHA:?}-${ATTEMPT:?}"
  test "$(cat REVISION)" = "$EXPECTED_SHA"
  shasum -a 256 mobile-qa.app.zip REVISION > actual
  cmp actual SHA256SUMS
  test "$(head -n 1 actual)" = "${PACKAGE_SHA256:?}  mobile-qa.app.zip"
  ditto -x -k mobile-qa.app.zip simulator
  set -- simulator/*.app
  test "$#" -eq 1
  test -d "$1"
  xcrun simctl install "${IOS_ID:?}" "$1"
  xcrun simctl launch "$IOS_ID" com.example.chronomobile.qa
)
```

### Maestro 2.14.0

在模板的 `mobile/` 或生成的独立项目根目录运行以下命令。使用与已安装 QA 包相同提交的用例，设置专用模拟器的 `DEVICE_ID` 和 QA 包名 `APP_ID`。每条用例从重新启动后的中文初始页开始。将 `starter` 替换成 `navigation` 或 `language` 可单独复测，失败时脚本返回非零退出码。截图和失败报告可能包含界面文字，请只使用可公开的样例数据。

Run the commands in the template's `mobile/` directory or the root of the generated project. Use flows from the same commit as the installed QA app. Set `DEVICE_ID` for one dedicated simulator and `APP_ID` to the QA app ID. Relaunch to the initial Chinese screen before each flow. Replace `starter` with `navigation` or `language` for a focused rerun. The script exits nonzero on failure. Use public sample data because screenshots and failure reports can include screen text.

```sh
out=$(mktemp -d)
echo "$out"
sh .maestro/test.sh "$DEVICE_ID" "$APP_ID" "$out" starter
```

<!-- template -->
### 模板仓库离线回归 · Offline regression in the template repository

在 macOS 模板仓库根目录运行 `sh .chrono-harness/verification/native_test_builds.sh`。它用模拟输入运行上面的安装命令和[工作流](../.github/workflows/native-test-builds.yml)中的打包检查，无需签名密钥、下载制品或启动设备。

On macOS, run `sh .chrono-harness/verification/native_test_builds.sh` from the template repository root. It exercises the [workflow's packaging checks](../.github/workflows/native-test-builds.yml) and installation commands with fixtures, without signing keys, artifact downloads or devices.
<!-- /template -->
