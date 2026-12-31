# 快速开始

[English](quickstart.md) · **简体中文**

## 创建并运行应用

只做 iOS 或 Android 应用时，按[移动端启动说明](../mobile/README.zh.md)生成独立项目，直接在生成目录的 `App.tsx` 写首页。下面的步骤用于网页和 API。

1. 在 GitHub 选择 **Use this template → Create a new repository**，然后克隆自己创建的仓库。[使用此模板](https://github.com/ChronoAIProject/chrono-app-template/generate)
2. 按本地启动说明安装工具并启动本机 Docker。在新仓库根目录运行已登记的开发命令。[本地启动与数据库选项](../README.zh.md#本地启动)

   ```sh
   mise trust
   mise run app-dev
   ```

3. 打开 <http://localhost:5173/zh/>，再访问同源的 <http://localhost:5173/api/app>。模板初始配置返回的 JSON 中，`name` 为 `Chrono Studio`，`layout` 为 `workspace`，`theme` 为 `nyx`。

## 预览并保存默认外观

1. 在本地门户选择**界面工作室**。填写公开名称，选好布局、配色和[可选模块](workspace.zh.md)，分别查看**桌面预览**和**手机预览**。浏览器会保存草稿。[布局和配色选项](../README.zh.md#选布局和配色)
2. 可以先**撤销**编辑或**恢复默认**。检查 JSON 后点击**导出配置**，用下载的文件替换仓库根目录的 `app.config.json`。若开启 [Agent 任务](reports.zh.md)，还需配置组织并单独授权。
3. 再次运行 `mise run app-dev`，让 API 重新加载配置。刷新首页和 `/api/app`，核对 `name`、`layout`、`theme` 和可选的 `modules` 与保存的配置一致后，提交 `app.config.json`。

## 写自己的首页

先把应用名改成自己的项目名，确认侧栏、首页和工作室预览一致。然后编辑 [AppPage.tsx](../web/src/AppPage.tsx)，把首页的资源链接替换成你的第一个业务操作。首页和工作室预览使用同一组件。文案分别在 [zh/app.json](../web/src/messages/zh/app.json) 和 [en/app.json](../web/src/messages/en/app.json)。侧栏在 [WorkspaceNavigation.tsx](../web/src/WorkspaceNavigation.tsx)，路由在 [locale.ts](../web/src/locale.ts)。可选模块默认关闭，按需开启。

只有准备把自己的仓库也作为模板时，才需要在 GitHub 勾选 **Template repository**。启动 Vite 时设置 `TEMPLATE_REPOSITORY=组织名/仓库名`，或作为网页 Docker 构建参数传入。创建入口使用此设置，源码链接由 `SOURCE_REPOSITORY` 决定。

## 验证并停止本地应用

无需发布权限。在仓库根目录运行 `mise run app-dev check`。确认两个本地账号都能在副本 A 发起授权、B 完成回调、C 读取会话，退出其中一个后另一个仍可用。配置读取结果中，`requests` 和 `success` 应都是 120，`p95_ms` 应小于 1000。最后一条消息应确认副本 B 停机前、停机期间和恢复后的 HTTP 与 WebSocket 检查通过。

用 `mise run app-dev down` 停止本地容器。数据库和密钥会保留，下次运行 `mise run app-dev` 可继续使用。

已有应用可按锁文件查找[助手 SDK 与工具权限](identity.zh.md)或[事件库与恢复示例](architecture.zh.md)。有发布权限并打算上线时，发布包含默认配置的分支。API 镜像会包含这份配置。按[部署指南](deployment.zh.md)核对就绪状态、应用网址和回退步骤。

## 使用 AI Agent 开发

在仓库根目录运行 `mise run harness-setup` 绑定 Chrono Harness 工具。按所用的编程 Agent 安装 [OpenChrono](https://github.com/ChronoAIProject/OpenChrono) 插件，使用其中的工程指南和开发流程。

| Agent 客户端 | 安装命令 |
| --- | --- |
| Codex | `codex plugin marketplace add ChronoAIProject/OpenChrono`，再执行 `codex plugin add openchrono@openchrono` |
| Claude Code | `/plugin install openchrono --marketplace ChronoAIProject/OpenChrono` |
| Antigravity (`agy`) | `agy plugin install https://github.com/ChronoAIProject/OpenChrono` |

使用需要 `openchrono` 命令的流程时，先[单独安装命令行工具](https://github.com/ChronoAIProject/OpenChrono/blob/06d2d91a342a1421549fe01bf308ee3a5a49ea5a/README.zh.md#安装插件与已发布-cli)，再用 `mise exec -- openchrono --version` 核对版本。CI 运行哪些后端检查取决于[仓库登记](../.chrono-harness/projects.json)。

开发时结合本仓根 [CLAUDE.md](../CLAUDE.md) 与内置[应用框架技能](../.agents/skills/app-frameworks/SKILL.md)完成运行库选型、代码实现与门禁验收。
