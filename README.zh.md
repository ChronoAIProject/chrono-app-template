# Chrono App Template

[English](README.md) · **简体中文**

开发者可以在示例站查看浏览器登录、Agent 身份、布局工作室和发布流程，再从模板创建自己的 Nyx 应用。网页使用 React、TypeScript 和 Vite，API 使用 Node.js。两者沿用 chrono-metaverse 的部署方式，共用一个站点域名，分别由 chrono-cd 把 `/` 和 `/api` 路由到独立服务。[打开示例站](https://chrono-app-starter-chronoai.apps.nyxid.ai/zh/) · [预览布局与配色](https://chrono-app-starter-chronoai.apps.nyxid.ai/zh/#studio) · [用此模板创建仓库](https://github.com/ChronoAIProject/chrono-app-template/generate)

![界面工作室的响应式布局预览](docs/studio.webp)

[中文互动身份指南](https://chrono-app-starter-chronoai.apps.nyxid.ai/zh/#identity) · [English interactive guide](https://chrono-app-starter-chronoai.apps.nyxid.ai/en/#identity) · [中文身份指南](docs/identity.zh.md) · [English identity guide](docs/identity.md)

## 本地启动

在 GitHub 点击 **Use this template → Create a new repository**，克隆自己的新仓库。准备 Node.js 24 LTS、npm 和 mise 后，在仓库根目录执行：

```sh
mise trust
mise run app-dev
```

首次启动会安装两个应用的依赖。打开 <http://localhost:5173/zh/>，进入**界面工作室**。页面从同源的 `/api/app` 读取配置，本地开发时 Vite 会把请求转给 3001 端口的 API。该命令还会安装 MongoDB 7.0.34，在本机回环地址的 27018 端口启动数据库。按 Ctrl+C 结束本地进程，数据保存在 `.local/mongodb/`。[使用已有开发数据库](infra/chrono-cd/README.zh.md#mongodb)

## 使用讨论区

打开**讨论区**可直接浏览公开话题。登录**账号**后可以发起个人话题、调整可见范围，或回复公开话题，包括其他组织发布的公开话题。组织成员可以发起内部讨论，发布为公开由组织管理员决定。受限话题已有的评论受到保护，删除这些评论前无法将话题改为公开。API 会在写入时核对权限。[在线讨论区](https://chrono-app-starter-chronoai.apps.nyxid.ai/zh/#discussions) · [权限与存储](api/README.zh.md#讨论空间)

## 选布局和配色

| 布局 | 适用场景 |
| --- | --- |
| 工作台（Workspace） | 并排展示操作入口与当前配置的工作台 |
| 画廊（Gallery） | 用卡片网格浏览工具、资源或项目 |
| 专注阅读（Focus） | 在窄幅单栏中阅读并完成一项任务 |
| ChronoAI 编辑式布局（`corporate`） | 企业或团队的分栏刊头与资源索引 |

在 **界面工作室** 任意搭配布局与 **NyxID**（紫色、黑曜石底）、**Metaverse CMA**（青柠色、石墨灰底）或 **ChronoAI**（品牌蓝、黑与白），可切换桌面与手机预览。浏览器会记住草稿。点击**导出配置**，用下载的文件替换仓库根目录的 `app.config.json`，把 `name` 改为应用名并提交。首页按该文件显示给所有访客。线上默认值随下一次 API 镜像发布生效。[NyxID 品牌规范](https://github.com/ChronoAIProject/Branding/blob/0d9efe7587198529bd89e9924f1db800c3192203/NyxID/README.md) · [ChronoAI 品牌规范](https://github.com/ChronoAIProject/Branding/tree/0d9efe7587198529bd89e9924f1db800c3192203/ChronoAI) · [metaverse 采用的 CMA 色彩定义](https://github.com/ChronoAIProject/chrono-metaverse/blob/bc8f94b1e3408d65c59ba92bf1a87f7f923ce180/web/src/styles/design-platform.css)

## 部署到 chrono-cd

1. 在**自己的仓库**运行 **Actions → Publish Nyx app**，填项目名和应用名。个人应用留空组织字段，组织应用填写自己的 NyxID 组织 UUID。
2. 打开该次运行的 **Summary**，按其中的命令登录 NyxID、下载规格并创建应用。私有 GHCR 包还需授予镜像拉取权限。
3. 在响应的 `url` 打开站点，用 Summary 的状态命令确认 `phase` 为 `ready`。以后发布同一个目标时，使用 Summary 中更新两个镜像的命令。[完整部署步骤、私有镜像与回退](infra/chrono-cd/README.zh.md)

已启用连续部署的仓库只需合并 PR。默认分支检查通过后，Actions 会构建并推送两个镜像，使用该仓库的生产部署凭据更新应用，核对线上就绪副本与镜像摘要。模板示例站使用这条流程。[在下游仓库启用 CI/CD](infra/chrono-cd/README.zh.md#启用自动部署)

## 登录、服务注册与可选助手

- 访客可在 **账号** 使用 NyxID 登录或退出。派生应用登记自己的 OAuth 客户端及回调地址，再将客户端密钥交给 API。[体验登录](https://chrono-app-starter-chronoai.apps.nyxid.ai/zh/#account) · [OAuth 接入](api/oauth.zh.md)
- 将站点的 `/api/openapi.json` 注册为 NyxID 自定义服务，授权的 Agent 即可调用 `getAppConfig` 和 `getMyIdentity`。[注册自己的服务](api/README.zh.md)
- Nyx Assistant 默认启用。要关闭聊天挂件，在 API 服务设置 `NYX_ASSISTANT_ENABLED=false`。启用时，浏览器按需从本站加载 Nyx Assistant SDK v0.2.4，npm 在构建时按锁文件校验发行包。访客在挂件内独立授权，子凭据仅保存在当前页面内存中。示例使用 SDK 官方转发服务。[Assistant SDK 说明](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/v0.2.4/README.md)

## 开发自己的功能

| 入口 | 修改内容 |
| --- | --- |
| [app.config.json](app.config.json) | 应用名称、默认布局和配色 |
| [web/src/AppPage.tsx](web/src/AppPage.tsx) | 首页内容、资源与操作入口 |
| [web/src/Studio.tsx](web/src/Studio.tsx) 和 [styles.css](web/src/styles.css) | 外观选择器、通用布局、调色板和响应式样式 |
| [api/src/app.mjs](api/src/app.mjs) | HTTP 接口。公开配置和健康探针开箱可用 |
| [NyxID 接入说明](api/README.zh.md) | 通过 OpenAPI 登记自己的服务并调用受保护的 `GET /api/v1/me` |

维护这个模板时，运行 `mise run harness-setup` 安装所选工程工具并绑定当前 origin 和默认分支。新仓首次安装、工具选装、PR 提醒和 Dependabot 用法见[工程工具说明](.chrono-harness/USAGE.zh.md)。应用验收与文件职责见[产品规范](spec/catalog.zh.md)和[登记表](.chrono-harness/FILEMAP.zh.md)。

## 添加语言

在 [locales.json](locales.json) 的语言列表加入语言代码和本地名称。英文（`en`）是默认语言。例如添加法语 `fr` 时，把 `web/src/messages/en/` 下每个功能的 JSON 复制到 `web/src/messages/fr/`，保留键和占位符并翻译值。语言选择器读取同一登记，缺少的消息键使用默认语言。法语版身份页路径是 `/fr/#identity`。[消息目录](web/src/messages)

助手会读取页面语言。SDK v0.2.4 自带英文和中文挂件文案。选择其他语言时，SDK 会尝试浏览器偏好中的受支持语言，然后使用自身默认语言。要让挂件也显示新增语言，需采用含相应词条的 SDK 版本。

英文文档使用原文件名，新增译文使用同一目录和语言后缀，例如 `README.fr.md`、`api/oauth.fr.md` 和 `docs/identity.fr.md`。更新各语言文档的切换链接，正文引用指向同语言指南。打开新语言的主页，验证切换语言后保留当前页面，登录回跳正常，设置指南可读。更新消息后运行[网页检查](.github/workflows/web.yml)。
