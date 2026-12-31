# 导航 · Navigation

首页可以切换语言或打开设置。点完成、按 Android 返回键或使用 iOS 辅助功能返回，可关闭设置并保留语言。重新加载后恢复中文。弹窗打开时忽略外部跳转。

Change language on Home or in Settings. Done, Android Back and iOS accessibility escape close Settings without changing the selected language. Reloading restores Chinese. Open dialogs ignore incoming links.

| 路径 · Route | 目标 · Destination |
| --- | --- |
| `home` | 首页 · Home |
| `settings` | 设置弹窗 · Settings dialog |

原生安装包使用当前环境的 scheme，例如 QA 包的 `chrono-mobile-qa://settings`。修改 scheme 后重新构建。只接受完整路径，不接受附加参数和片段。链接不能改变语言或授权。

Use the installed build’s scheme, for example `chrono-mobile-qa://settings` for QA. Rebuild after changing schemes. [Route validation](src/routes.ts) accepts only the exact paths above. Links cannot change the language or consent. Expo Go uses the Metro URL with a /--/ separator.

按[启动说明](README.zh.md)打开应用。每次从中文首页开始，选择对应设备的命令。Follow [setup](README.md) first. Run the commands for your device from a fresh Chinese session. On Android, keep the adb reverse mapping active until the last command.

```sh
maestro test --device "$ANDROID_ID" -e APP_ID=host.exp.exponent .maestro/navigation.yaml
adb -s "$ANDROID_ID" shell am start -W -a android.intent.action.VIEW -d exp://127.0.0.1:8096/--/settings -p host.exp.exponent

maestro test --device "$IOS_ID" -e APP_ID=host.exp.Exponent .maestro/navigation.yaml
xcrun simctl openurl "$IOS_ID" exp://127.0.0.1:8096/--/settings
```
