# 谁在 Nyx 应用中执行操作？

打开**账户**可以查看当前登录此应用的人。打开 **Nyx Assistant** 可以为聊天授权一把 Agent Key。访客可以从任一入口开始。网站通过 OpenID Connect 验证浏览器用户，Assistant SDK 则向 NyxID 核验这次为页面授权的 Agent Key 归谁所有、能访问哪些服务。[配置浏览器登录](../api/oauth.zh.md) · [Assistant SDK](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/e2717685e41b39fef7704f1683b05dd6da24dbb2/README.md)

## 四种使用状态

| 浏览器会话 | Assistant 连接 | 访客可以做什么 |
| --- | --- | --- |
| 未登录 | 未连接 | 浏览公开页面，登录网站，或开始 Assistant 授权。 |
| 已登录 | 未连接 | 在账户页查看已核验的账户 ID，回复公开话题。开始聊天时仍需授权 Agent Key。 |
| 未登录 | 已连接 | 使用获准的服务聊天。账户页仍提供网站登录入口。 |
| 已登录 | 已连接 | 同时使用两项功能。浏览器用户和 Key 所有者可以是不同的人，Key 也可以归组织所有。 |

账户页的**退出登录**会删除本次会话用于查询组织的服务端授权记录，并清除本站 Cookie。Assistant 中的**断开连接**会向 NyxID 撤销本次发放的子凭据。父 Agent Key 和其他子凭据各有自己的有效期。切换网站登录账户后，现有 Assistant 授权仍属于原 Key。要撤销该子凭据并改用另一把 Key，须先明确执行断开连接。撤销请求失败时，可以前往 NyxID 查看实际凭据状态。[SDK 授权与撤销](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/e2717685e41b39fef7704f1683b05dd6da24dbb2/src/widget-auth.ts) · [NyxID 子凭据生命周期](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/auth_agent_key_login_service.rs)

## 浏览器用户怎样登录

1. 应用所有者为当前部署注册保密 OAuth 客户端，并登记精确的回调路径 `/api/auth/nyxid/callback`。客户端 ID 标识这个应用。客户端秘密和 Cookie 加密密钥只保存在 API 服务端。
2. 访客在 NyxID 登录。API 用 PKCE S256 交换授权码，核对 state 和 nonce，验证 ID token 的签名、签发方、受众及有效期，再读取已核验的主体 ID 和显示名称。
3. API 设置加密的 HttpOnly 会话 Cookie。页面通过 `GET /api/auth/nyxid/session` 读取个人资料。会话最长一小时；ID token 提前到期时，会话随之到期。退出登录清除本机的应用会话。[配置与验证浏览器登录](../api/oauth.zh.md)

## 谁能打开讨论话题？

任何人都可以阅读公开话题，发评论需在本站登录。个人可以创建仅自己可见的私有话题。对于组织内部话题，API 核对访问令牌的主体，再向 NyxID 查询访问者的当前角色。观察者可以阅读，成员可以发起和回复内部话题，管理员还可以代表组织公开话题。管理员尝试公开话题时，已有的内部评论仍受保护。[讨论区权限](../api/README.zh.md#讨论空间)

## 聊天挂件怎样取得授权

应用默认显示挂件。在 API 上设置 `NYX_ASSISTANT_ENABLED=false` 可以关闭它。访客点击**连接**后，前往 NyxID 核对授权码并选择或创建父 Agent Key。SDK 取得可单独撤销的子凭据，向 NyxID 核验授权，再经 SDK 转发服务发起调用。父 Key 的秘密留在 NyxID。

挂件传入 `key_source=new` 预选新建专用 Key，并为文字聊天申请 `proxy` 权限和 `llm-nyx`、`chrono-llm-public` 两个服务。返回后，SDK 要求具备 `proxy`，允许额外的 `read`，拒绝其他 scope。它核对已授权连接是否处于活跃状态、是否正好覆盖这两个服务，并拒绝全服务访问及节点访问。模板设置 `data-voice="false"` 关闭语音。要让智能体调用自己部署的业务 API，还须授权该应用对应的服务连接。应用仍需独立验证访客身份及组织角色。[挂件默认值](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/e2717685e41b39fef7704f1683b05dd6da24dbb2/src/widget.ts) · [SDK 授权核验](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/e2717685e41b39fef7704f1683b05dd6da24dbb2/src/widget-auth.ts)

模板设置 `data-storage="memory"`，已经取得的子凭据只保存在当前页面内存，刷新会丢弃本地副本。**尚未完成的授权请求**可暂存在当前标签页的 session storage，访客刷新后仍可以在请求到期前继续。要撤销 NyxID 端的子凭据，使用挂件的断开连接操作。[SDK 存储与待完成请求](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/e2717685e41b39fef7704f1683b05dd6da24dbb2/src/widget-auth.ts)

## 智能体怎样调用业务 API

应用所有者向 NyxID 登记应用的 HTTPS 根地址和 `/api/openapi.json`，开启签名身份传递，并为 API 配置签发方、JWKS 地址、受众及服务连接 ID。获授权的智能体通过这个连接调用 `GET /api/v1/me`。NyxID 为这次请求注入新的 `X-NyxID-Identity-Token`。API 验证签名、目标服务及有效期，在当前进程中核对令牌 ID 尚未使用，随后返回 `subject` 和 `serviceId`。这条路径可以验证登记的连接。配置完成后，在浏览器直接访问会返回 401。新应用尚未启用身份验证时返回 503。[登记服务并验证代理调用](../api/README.zh.md) · [NyxID 签发实现](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/identity_service.rs)

部署也有所有者。chrono-cd 应用可以归个人或组织所有。GitHub Actions 使用范围受限的部署凭据更新镜像，该凭据保存在 GitHub 部署环境中。OAuth 客户端 ID、Agent Key ID、服务连接 ID 和部署所有者 ID 分别标识不同对象。[部署自己的应用](../infra/chrono-cd/README.zh.md) · [限制部署凭据权限](../infra/chrono-cd/credentials.zh.md)

## 业务需要关联两种身份时

模板允许浏览器登录和 Assistant 独立使用。如果产品将让智能体代表当前用户访问私有资源或执行操作，应先定义绑定条件。

1. 在服务端验证浏览器会话，通过可信签发方和 `sub` 标识用户。向 NyxID 核验 Agent Key，读取 SDK 的 `ownerType` 和 `ownerId`（对应 NyxID 的 `owner_type` 和 `owner_id`）、标识父 Agent Key 的 `keyId`、标识子凭据的 `credentialId`，并核对有效期和实际可访问服务。旧版响应可能省略 `ownerType`，依赖所有者类型的绑定应等到类型得到核验后才生效。显示名称和邮箱用于展示。[SDK 身份字段](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/e2717685e41b39fef7704f1683b05dd6da24dbb2/src/agent-identity.ts)
2. 个人绑定要求所有者类型为 `personal`，所有者 ID 与同一 NyxID 实例中已核验的浏览器主体一致。挂件支持用 `data-owner-id` 绑定个人，并用 `data-catalog-services` 指定必需的目录服务。连接前设置目标身份，切换账户或工作区时重新创建挂件。后端须独立核验每项受保护操作的授权。
3. 组织 Key 要核对组织 ID、用户目前的成员身份及访问目标资源所需的角色。批准这把 Key 的人、拥有它的组织和浏览器用户可以是不同主体。同时核对服务、操作及资源权限。身份、成员资格或范围无法确认时，拒绝受保护操作。
4. 分别验证个人账户不匹配、组织成员权限不足、子凭据已撤销、浏览器会话已到期和其他标签页切换账户。绑定失败后，受保护的操作应不可用。界面应提示用户更换哪个账户或连接，以及断开时会撤销哪项访问权。[NyxID Agent Key 登录实现](https://github.com/ChronoAIProject/NyxID/blob/f1661b635c79e1d08dbf3c483ebae218b2f30338/backend/src/services/auth_agent_key_login_service.rs)

[English](identity.md) · [模板快速入门](../README.zh.md)
