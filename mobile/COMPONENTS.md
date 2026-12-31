# 原生控件 · Native controls

在 [App.tsx](App.tsx) 里替换首页内容。应用名和主题色来自 [app.json](app.json)，中英文按钮文案在 [messages.ts](src/messages.ts)。改名、换色后重新加载，核对首页和设置中的按钮。

Replace the home content in [App.tsx](App.tsx). Set the name and accent in [app.json](app.json) and edit button labels in [messages.ts](src/messages.ts). Reload and check Home and Settings.

| 文件 · File | 用法 · Usage |
| --- | --- |
| [Controls.tsx](src/Controls.tsx) | 用 `Button` 指定图标、文案、点击处理和测试标识。用 `TextField` 显示受控输入、锁定与错误状态。Buttons accept an icon, label, handler and test ID. Fields accept a value, change handler, lock state and error. |
| [Feedback.tsx](src/Feedback.tsx) | `Dialog` 处理滚动、键盘和返回，`Toast` 提供读屏提示，`Notice` 显示加载、空白和错误状态。Use `ChoiceList` for short lists. It renders every row. |
| [starter.ts](src/starter.ts) | 处理语言和设置状态。Keep screen changes independent of rendering and optional QA sharing. |

在 [启动说明](README.zh.md) 中选择设备，运行 `.maestro/starter.yaml` 和 `.maestro/language.yaml`。每次从重新加载的中文首页开始。Follow [setup](README.md) and reload the app in Chinese before each flow.
