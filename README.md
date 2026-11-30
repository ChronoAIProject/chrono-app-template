# Chrono App Template

用这个模板创建自己的 Nyx 应用。网页使用 React、TypeScript 和 Vite，API 使用 Node.js。两者沿用 chrono-metaverse 的部署方式，共用一个站点域名，分别由 chrono-cd 把 `/` 和 `/api` 路由到独立服务。[打开示例站](https://chrono-app-starter-chronoai.apps.nyxid.ai/) · [预览布局与配色](https://chrono-app-starter-chronoai.apps.nyxid.ai/#studio) · [用此模板创建仓库](https://github.com/ChronoAIProject/chrono-app-template/generate)

![界面工作室中并排显示实际网页、三种布局和两种品牌配色](docs/studio.webp)

## 本地启动

在 GitHub 点击 **Use this template → Create a new repository**，克隆自己的新仓库。准备 Node.js 24 LTS、npm 和 mise 后，在仓库根目录执行：

```sh
mise trust
mise run app-dev
```

首次启动会安装两个应用的依赖。打开 <http://localhost:5173>，点击 **Customize interface**。页面从同源的 `/api/app` 读取配置，本地开发时 Vite 会把请求转给 3001 端口的 API。按 Ctrl+C 结束两个服务。

## 选布局和配色

| 布局 | 适用场景 |
| --- | --- |
| Workspace | 并排展示操作入口与当前配置的工作台 |
| Gallery | 用卡片网格浏览工具、资源或项目 |
| Focus | 在窄幅单栏中阅读并完成一项任务 |

在 **Interface studio** 任意搭配布局与 **NyxID**（紫色、黑曜石底）或 **Metaverse CMA**（青柠色、石墨灰底），可切换桌面与手机预览。浏览器会记住草稿。点击 **Export config**，用下载的文件替换仓库根目录的 `app.config.json`，把 `name` 改为应用名并提交。首页按该文件显示给所有访客。线上默认值随下一次 API 镜像发布生效。[NyxID 品牌规范](https://github.com/ChronoAIProject/Branding/blob/0d9efe7587198529bd89e9924f1db800c3192203/NyxID/README.md) · [metaverse 采用的 CMA 色彩定义](https://github.com/ChronoAIProject/chrono-metaverse/blob/bc8f94b1e3408d65c59ba92bf1a87f7f923ce180/web/src/styles/design-platform.css)

## 部署到 chrono-cd

1. 在**自己的仓库**运行 **Actions → Publish Nyx app**，填项目名和应用名。个人应用留空组织字段，组织应用填写自己的 NyxID 组织 UUID。
2. 打开该次运行的 **Summary**，按其中的命令登录 NyxID、下载规格并创建应用。私有 GHCR 包还需授予镜像拉取权限。
3. 在响应的 `url` 打开站点，用 Summary 的状态命令确认 `phase` 为 `ready`。以后发布同一个目标时，使用 Summary 中更新两个镜像的命令。[完整部署步骤、私有镜像与回退](infra/chrono-cd/README.md)

已启用连续部署的仓库只需合并 PR。默认分支检查通过后，Actions 会构建并推送两个镜像，使用该仓库的生产部署凭据更新应用，核对线上就绪副本与镜像摘要。模板示例站使用这条流程。[在下游仓库启用 CI/CD](infra/chrono-cd/README.md#启用自动部署)

## 登录、服务注册与可选助手

- 访客可在 **Account** 使用 NyxID 登录或退出。派生应用登记自己的 OAuth 客户端及回调地址，再将客户端密钥交给 API。[体验登录](https://chrono-app-starter-chronoai.apps.nyxid.ai/#account) · [OAuth 接入](api/oauth.md)
- 将站点的 `/api/openapi.json` 注册为 NyxID 自定义服务，授权的 Agent 即可调用 `getAppConfig` 和 `getMyIdentity`。[注册自己的服务](api/README.md)
- 可选助手使用 Nyx Assistant SDK v0.2.4。构建时 npm 按锁文件校验官方发行包。API 服务环境变量 `NYX_ASSISTANT_ENABLED=true` 时，网页从本站按需加载聊天挂件。省略或关闭该变量时不加载 SDK。示例站已开启文字聊天，用户在挂件内单独授权 NyxID，子凭据仅保留在本页内存。默认使用 SDK 官方转发服务。[Assistant SDK 说明](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/v0.2.4/README.md)

## 开发自己的功能

| 入口 | 修改内容 |
| --- | --- |
| [app.config.json](app.config.json) | 应用名称、默认布局和配色 |
| [web/src/AppPage.tsx](web/src/AppPage.tsx) | 首页内容、资源与操作入口 |
| [web/src/Studio.tsx](web/src/Studio.tsx) 和 [styles.css](web/src/styles.css) | 外观选择器、通用布局、调色板和响应式样式 |
| [api/src/app.mjs](api/src/app.mjs) | HTTP 接口。公开配置和健康探针开箱可用 |
| [NyxID 接入说明](api/README.md) | 通过 OpenAPI 登记自己的服务并调用受保护的 `GET /api/v1/me` |

维护这个模板时，运行 `mise run harness-setup` 安装所选工程工具并绑定当前 origin 和默认分支。新仓首次安装、工具选装、PR 提醒和 Dependabot 用法见[工程工具说明](.chrono-harness/USAGE.md)。应用验收与文件职责见[产品规范](spec/catalog.json)和[登记表](.chrono-harness/FILEMAP.md)。
