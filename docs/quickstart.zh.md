# 快速开始

[English](quickstart.md) · **简体中文**

## 创建并运行应用

1. 在 GitHub 选择 **Use this template → Create a new repository**，然后克隆自己创建的仓库。[使用此模板](https://github.com/ChronoAIProject/chrono-app-template/generate)
2. 按本地启动说明安装工具并启动本机 Docker。在新仓库根目录运行已登记的开发命令。[本地启动与数据库选项](../README.zh.md#本地启动)

   ```sh
   mise trust
   mise run app-dev
   ```

3. 打开 <http://localhost:5173/zh/>，再访问同源的 <http://localhost:5173/api/app>。模板初始配置返回的 JSON 中，`name` 为 `Chrono Studio`，`layout` 为 `workspace`，`theme` 为 `nyx`。

## 预览并保存默认外观

1. 在本地门户选择**界面工作室**。选好布局和配色，分别查看**桌面预览**和**手机预览**。浏览器会保存草稿。[布局和配色选项](../README.zh.md#选布局和配色)
2. 点击**导出配置**，用下载的文件替换仓库根目录的 `app.config.json`，将 `name` 改为应用的显示名称。
3. 再次运行 `mise run app-dev`，让 API 重新加载配置。刷新首页和 `/api/app`，核对 `name`、`layout`、`theme` 与保存的配置一致后，提交 `app.config.json`。

## 验证并停止本地应用

无需发布权限。在仓库根目录运行 `mise run app-dev check`。确认两个本地账号都能在副本 A 发起授权、B 完成回调、C 读取会话，退出其中一个后另一个仍可用。配置读取结果中，`requests` 和 `success` 应都是 120，`p95_ms` 应小于 1000。最后一条消息应确认副本 B 停机前、停机期间和恢复后的 HTTP 与 WebSocket 检查通过。

用 `mise run app-dev down` 停止本地容器。数据库和密钥会保留，下次运行 `mise run app-dev` 可继续使用。

已有应用可按锁文件查找[助手 SDK 与工具权限](identity.zh.md)或[事件库与恢复示例](architecture.zh.md)。有发布权限并打算上线时，发布包含默认配置的分支。API 镜像会包含这份配置。按[部署指南](deployment.zh.md)核对就绪状态、应用网址和回退步骤。
