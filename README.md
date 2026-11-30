# Chrono App Template

**English** · [简体中文](README.zh.md)

Build a Nyx app from this GitHub template. The developer portal shows how to connect browser sign-in and agent identity, customize the interface, and publish your own site through chrono-cd. React and TypeScript serve the web interface at `/`. A Node.js API runs as a separate service on the same origin at `/api`. [Use this template](https://github.com/ChronoAIProject/chrono-app-template/generate) · [Open the developer portal](https://chrono-app-starter-chronoai.apps.nyxid.ai/en/) · [中文开发者站](https://chrono-app-starter-chronoai.apps.nyxid.ai/zh/)

## Run your own app

Choose **Use this template → Create a new repository** and clone the new repository. Install Node.js 24 LTS, npm and mise. Run the following commands at the repository root.

```sh
mise trust
mise run app-dev
```

Open <http://localhost:5173>. The first start installs both packages. Vite forwards same-origin API requests to port 3001. The same task installs and runs MongoDB 8.0.23 on loopback port 27018. Data persists under `.local/mongodb/`. Press Ctrl+C to stop the local services. [Use an existing database](infra/chrono-cd/README.md#mongodb)

## Connect identity

Choose **Identity guide** in the portal to follow a request from a browser or an agent and see which identity reaches the app. Open **Account** to try NyxID sign-in. Use your deployment's own OAuth client for browser sessions and register its OpenAPI document so authorized agents can invoke `getAppConfig` and `getMyIdentity`. [Interactive guide](https://chrono-app-starter-chronoai.apps.nyxid.ai/en/#identity) · [中文互动指南](https://chrono-app-starter-chronoai.apps.nyxid.ai/zh/#identity) · [Identity guide](docs/identity.md) · [中文身份指南](docs/identity.zh.md) · [Browser OAuth setup](api/oauth.md) · [Register your API](api/README.md)

Nyx Assistant is enabled by default. Set `NYX_ASSISTANT_ENABLED=false` on the API service to disable the chat widget. When enabled, the browser loads the bundled Nyx Assistant SDK on demand. The lockfile pins v0.2.4 and npm checks the release package integrity. Visitors authorize the widget separately. The derived credential stays in page memory. The example uses the SDK's official relay. [Nyx Assistant SDK](https://github.com/ChronoAIProject/nyx-assistant-sdk/blob/v0.2.4/README.md)

## Try the discussion spaces

Open **Discussions** to browse public threads without signing in. Sign in on the **Account** page to start a personal discussion, change its visibility or reply to a public thread, including one published by another organization. In the organization space, members can start internal threads. An administrator controls publication. Comments added to a restricted thread keep their original audience until they are removed. The API enforces that rule on every write. [Live discussions](https://chrono-app-starter-chronoai.apps.nyxid.ai/en/#discussions) · [Permissions and storage](api/README.md#discussion-spaces)

## Choose a layout and palette

| Layout | Use it for |
| --- | --- |
| Workspace | A dashboard with actions alongside the current configuration |
| Gallery | A card grid for projects, resources or tools |
| Focus | A single task or reading column |
| ChronoAI editorial (`corporate`) | A split masthead and a resource index for a company or team |

Open **Interface studio** and combine a layout with **NyxID** (violet on obsidian), **Metaverse CMA** (lime on graphite) or **ChronoAI** (brand blue, black and white). Preview desktop and mobile sizes. The browser keeps the draft. Use **Export config** to replace the repository's `app.config.json`, set `name` to your app's name and commit. The next API image publishes these defaults for all visitors. [Try the studio](https://chrono-app-starter-chronoai.apps.nyxid.ai/en/#studio) · [NyxID brand guidelines](https://github.com/ChronoAIProject/Branding/blob/0d9efe7587198529bd89e9924f1db800c3192203/NyxID/README.en.md) · [ChronoAI brand guidelines](https://github.com/ChronoAIProject/Branding/tree/0d9efe7587198529bd89e9924f1db800c3192203/ChronoAI) · [CMA design tokens](https://github.com/ChronoAIProject/chrono-metaverse/blob/bc8f94b1e3408d65c59ba92bf1a87f7f923ce180/web/src/styles/design-platform.css)

![Interface studio showing a responsive layout preview](docs/studio.webp)

## Deploy through chrono-cd

1. Open **Actions → Publish Nyx app** in your new repository. Enter a project and app name. Leave the organization empty for a personal app, or enter your organization's NyxID UUID.
2. In the successful run's **Summary**, follow the commands to sign in, download the manifests and create the app. Private GHCR packages require pull access.
3. Open the `url` in the response. Check the status command in the Summary for `phase: ready`, ready service replicas and a serving route.

To deploy on merge, configure your repository's default branch, destination variables and production credential. Actions checks the app, publishes both images and verifies the running image digests before reporting the deployment URL. [Deployment, updates and rollback](infra/chrono-cd/README.md) · [Production credential setup](infra/chrono-cd/credentials.md)

## Extend the portal

| Change | Starting point |
| --- | --- |
| Name, default layout or palette | [App configuration](app.config.json) |
| Navigation, overview or studio | [Web entry point](web/src/main.tsx), [overview](web/src/AppPage.tsx), [interface studio](web/src/Studio.tsx) |
| HTTP routes and agent discovery | [API implementation](api/src/app.mjs), [OpenAPI document](api/src/openapi.json) |
| Documentation and interface language | [Locale registry](locales.json), [message catalogs](web/src/messages), [identity guide](docs/identity.md) |

### Add another language

Add the language code and native label to `locales.json`. English (`en`) is the default. Use the same code for the URL, catalogs and translations, for example `fr`, `/fr/#identity` and `README.fr.md`. Copy each feature catalog from `web/src/messages/en/` into `web/src/messages/fr/` and translate values while preserving keys and placeholders. The language selector reads the registry and the UI falls back to default messages for missing keys.

The assistant reads the document language. SDK v0.2.4 supplies English and Chinese widget labels. For another language, the SDK tries its supported browser preferences and then its own default. To translate the widget itself, use an SDK release that includes that catalog.

Keep the English edition at each unsuffixed Markdown path. For each new language add a sibling such as `api/oauth.fr.md` and `docs/identity.fr.md`, translate the text and point its links to the corresponding editions. Include the new language in the selectors of related documents. Open the localized portal, switch languages within a page, follow its setup links and check both sign-in and return navigation. Run the registered web checks after editing the catalogs. [Web checks](.github/workflows/web.yml)

For work on this repository, run `mise run harness-setup` to bind the installed development tools to the current origin and default branch. [Engineering tools](.chrono-harness/USAGE.md) · [Working rules in English](CLAUDE.en.md) · [File registry](.chrono-harness/FILEMAP.md) · [Product requirements](spec/catalog.json)
