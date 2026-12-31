# Chrono App Template

**English** · [简体中文](README.zh.md)

Build a Nyx app from this GitHub template. The developer center shows how to connect browser sign-in and agent identity, customize the interface, and publish your own site through chrono-cd. React and TypeScript serve the web interface at `/`. A Rust API built with Axum, Kameo, Tokio and MongoDB runs as a separate service on the same origin at `/api`. [Use this template](https://github.com/ChronoAIProject/chrono-app-template/generate) · [Open the developer center](https://chrono-app-starter-chronoai.apps.nyxid.ai/en/developers) · [中文开发者中心](https://chrono-app-starter-chronoai.apps.nyxid.ai/zh/developers)

## Start your project

- **Web app**. Create a repository from the template above, clone it and follow [local setup](#run-your-own-app). Pick the name, layout and colors in Studio. Export and replace [app.config.json](app.config.json). Optional workspace modules start disabled.
- **Your home page**. Edit [web/src/AppPage.tsx](web/src/AppPage.tsx) to change both Home and the Studio preview. Edit labels in [en/app.json](web/src/messages/en/app.json) and [zh/app.json](web/src/messages/zh/app.json) and the sidebar in [WorkspaceNavigation.tsx](web/src/WorkspaceNavigation.tsx).
- **Mobile only**. Follow [React Native setup](mobile/README.md) to generate a standalone app with your name, brand color and application IDs. Start with `App.tsx` in the generated directory. No web server or API is required.

[Quick start](https://chrono-app-starter-chronoai.apps.nyxid.ai/en/developers/quickstart) · [API, identity and Assistant](https://chrono-app-starter-chronoai.apps.nyxid.ai/en/developers/identity) · [Architecture and data](https://chrono-app-starter-chronoai.apps.nyxid.ai/en/developers/architecture) · [Deploy and verify](https://chrono-app-starter-chronoai.apps.nyxid.ai/en/developers/deployment)

To develop an app from this template with a coding agent in Codex, Claude Code or Antigravity, install the [OpenChrono](https://github.com/ChronoAIProject/OpenChrono) plugin alongside this repository's Chrono Harness checks and local [application frameworks skill](.agents/skills/app-frameworks/SKILL.md). [Install OpenChrono](docs/quickstart.md#develop-with-ai-agents)

To use a deployed site with a terminal agent, give the agent the site's HTTPS origin and the participation skill. It covers official CLI installation, headless sign-in, personal connections and verifying a requested action. [Read the participation skill](https://raw.githubusercontent.com/ChronoAIProject/chrono-app-template/8cc780bee962072e7c8d3827a27403e6eceb53f0/.agents/skills/chrono-app-participate/SKILL.md)

New apps use Summer, MongoDB and Redis. Follow [sign-in and proxy verification](docs/architecture.md#how-sign-in-obtains-a-verification-key) to see how this site refreshes signing keys. Cargo fetches the library pinned in the [API lockfile](api/Cargo.lock). Try other features in the [matching library checkout](https://github.com/ChronoAIProject/chrono-app-runtime/blob/52d947849e89f43cd702556e1184dd4afe92a28c/README.md). [Incremental adoption and rollback](docs/architecture.md#upgrades-and-rollback) · [Local reliability lab](docs/reliability-lab.md)

## Runtime architecture

The architecture guide follows requests from the browser through chrono-cd to the API, NyxID and MongoDB. It explains ReplayGuard and compares MongoDB CRUD, ordered actor commands, and indexed MongoDB and Elasticsearch read models. [Request routing and recovery](docs/architecture.md#runtime-architecture) · [Storage and scaling](docs/architecture.md#choosing-storage-and-scaling-the-service)

## Run your own app

Choose **Use this template → Create a new repository** and clone the new repository. Install mise, Docker with Compose and Buildx, curl, jq and OpenSSL. Start your local Docker engine. Run the following commands at the repository root.

```sh
mise trust
mise run app-dev
```

Open <http://localhost:5173>. Local NyxID is at <http://localhost:3000>. First startup creates two local test accounts and a confidential OAuth client. Find `chrono-app/dev-cluster/keys/account.json` and `second.json` under the directory returned by `git rev-parse --path-format=absolute --git-common-dir`. Keep these credentials private and local.

Run `mise run app-dev check` to verify cross-replica sign-in, account isolation at logout, concurrent reads and single-replica recovery. Run `mise run app-dev down` to stop containers and retain data and keys. [Local cluster and isolation](infra/chrono-cd/README.md#mongodb)

### Preview web controls only

With Node.js 24, run these commands at the repository root. Open the [Developer Center](http://127.0.0.1:5194/en/developers) to try controls and read the quickstart. Home, Studio and account features need the API from the full local setup.

```sh
npm ci --prefix web
npm run dev --prefix web -- --host 127.0.0.1 --port 5194 --strictPort
```

See [browser checks](web/mobile-ios.md) for desktop and touch input, rotation, keyboard and form validation.

## Connect identity

Choose **API, identity and Assistant** in the developer center to follow a request from a browser or an agent and see which identity reaches the app. Choose **Account → Sign in with NyxID** in the header. Open the same menu to check your identity or sign out. Use your deployment's own OAuth client for browser sessions and register its `/api/nyxid/openapi.json` document so authorized agents can invoke `getAppConfig` and `getMyIdentity`. [Identity guide](docs/identity.md) · [中文身份指南](docs/identity.zh.md) · [Browser OAuth setup](api/oauth.md) · [Register your API](api/README.md)

## Use Nyx Assistant

Open **Nyx Assistant**, choose **Text only** or **Text and voice calls**, then approve the requested services in NyxID. Try “Show me the Gallery layout in the CMA palette on mobile” in text chat. To talk, leave the composer empty and select **Voice call**. The Assistant requests the browser’s default microphone. If there is no microphone, you can keep typing and call again after connecting one. Open **Settings** and clear **Enable voice calls** to turn voice off. Your browser remembers this choice for the site. Text and temporary voice calls can use the same portal tools. For private discussions, sign in to the portal with the personal account that owns the Assistant key. [Assistant identity, permissions and storage](docs/identity.md)

The API enables the widget by default. Set `NYX_ASSISTANT_ENABLED=false` to turn it off. The browser loads the SDK from the app’s own bundle and uses the official SDK relay. Dependabot checks SDK release tags, web npm packages, Rust crates and GitHub Actions daily. The web lockfile pins the SDK commit. [Web dependencies](web/package.json) · [SDK releases](https://github.com/ChronoAIProject/nyx-assistant-sdk/releases)

## Use the workspace

Collapse the sidebar on desktop or open the navigation drawer on a small screen. Press Escape to return. The account page separates browser sign-in, service setup and Assistant Key verification. The organization permissions link appears after the app confirms administrator access.

Discussion and permission drafts live in memory on the current page. Switching languages keeps edits intact. Leaving the editor prompts you to confirm. If a policy save fails, check the current version first. Applying your edits updates the editor. Review the differences and save again to publish. A change of account, organization or administrator access clears the old permission draft.

[Optional workspace modules](docs/workspace.md) covers the inbox, connection checks, scoped activity table and session-only consent for analytics. All four start disabled. See [Web Vitals in PostHog](docs/workspace.md#web-vitals-in-posthog) to compare iOS and Android performance in the main app. [Agent tasks](docs/reports.md) adds optional organization reports with independent approvals and usage receipts. It starts disabled with no grants.

## Try the discussion spaces

Open **Discussions** to browse public threads without signing in. Sign in on the **Account** page to start a personal discussion, change its visibility or reply to a public thread, including one published by another organization. In the organization space, members can start internal threads. An administrator controls publication. Comments added to a restricted thread keep their original audience until they are removed. The API enforces that rule on every write. [Live discussions](https://chrono-app-starter-chronoai.apps.nyxid.ai/en/discussions) · [Permissions and storage](api/README.md#discussion-spaces)

## Choose a layout and palette

| Layout | Use it for |
| --- | --- |
| Workspace | A dashboard with actions alongside the current configuration |
| Gallery | A card grid for projects, resources or tools |
| Focus | A single task or reading column |
| ChronoAI editorial (`corporate`) | A split masthead and a resource index for a company or team |
| Observatory (`observatory`) | A panoramic scene with resource links and configuration readouts in a floating console |

TruReturing Live contributes three scene styles. **Holo** (`holo`) pairs a cyan orbital station with spiral stars. **Matrix** (`matrix`) draws green binary rain over a radar grid. **Light** (`light`) shows an engraved astrolabe and frosted geometry in daylight. The portal uses its own resources and app configuration in the observatory console. [Upstream visual reference](https://github.com/the-omega-institute/trureturing-live/tree/d907967f27b7e7feda791f157aa1a583444b23c0#architecture--interactive-views) · [MIT license](web/public/trureturing-license.txt)

Open **Interface studio** and combine any layout with a TruReturing style, **NyxID** (violet on obsidian), **Metaverse CMA** (lime on graphite) or **ChronoAI** (brand blue, black and white). Enter your public app name and select modules. Preview desktop and mobile sizes. Undo an edit or reset to the deployed defaults. Inspect the public JSON before choosing **Export config**. Replace the root `app.config.json` with the download and commit it. The next API image publishes these defaults for all visitors. [Try the studio](https://chrono-app-starter-chronoai.apps.nyxid.ai/en/studio)

Open **Developer Center → Component preview** to try six palettes, field validation and pending actions locally. This example sends no data and leaves the Studio draft untouched. To omit the preview, set `VITE_COMPONENT_PREVIEW=false` in the web build environment. Reuse [the shared controls](web/src/ui/Controls.tsx) in other pages. They adapt the button, input and badge from [Untitled UI React](https://github.com/untitleduico/react/tree/bff7606f3ce705f0ba5984f383f11f865024e1f7/components/base) under its [MIT license](web/public/untitled-ui-license.txt). The React Aria controls use the template’s colors and Lucide icons. Tailwind scans only `web/src/ui` for `ui:` utilities with Preflight omitted.

New pages inherit the active palette, text color and font. Use the same CSS variables in your components, for example `background: var(--panel)` and `color: var(--fg)`. To apply your brand across the app, add a rule after the preset layer in [theme.css](web/src/theme.css).

```css
:root {
  --accent: #087e78;
  --on-accent: white;
  --text-accent: #68d9d0;
}
```

![Interface studio showing a responsive layout preview](docs/studio.webp)

## Deploy through chrono-cd

1. Open **Actions → Publish Nyx app** in your new repository. Enter a project and app name. Leave the organization empty for a personal app, or enter your organization's NyxID UUID.
2. In the successful run's **Summary**, follow the commands to sign in, download the manifests and create the app. Private GHCR packages require pull access.
3. Open the `url` in the response. Check the status command in the Summary for `phase: ready`, ready service replicas and a serving route.

To deploy on merge, configure your repository's default branch, destination variables and production credential. Actions checks the app, publishes both images and verifies the running image digests before reporting the deployment URL. [Deployment, updates and rollback](infra/chrono-cd/README.md) · [Production credential setup](infra/chrono-cd/credentials.md)

## Extend the portal

| Change | Starting point |
| --- | --- |
| Name, layout, palette or modules | [App configuration](app.config.json) |
| Navigation, overview or studio | [Web entry point](web/src/main.tsx), [overview](web/src/AppPage.tsx), [interface studio](web/src/Studio.tsx) |
| HTTP routes and agent discovery | [API implementation](api/src/main.rs), [OpenAPI definition](api/src/catalog.rs) |
| Documentation and interface language | [Locale registry](locales.json), [message catalogs](web/src/messages), [identity guide](docs/identity.md) |

### Add another language

Add the language code and native label to `locales.json`. English (`en`) is the default. Use the same code for the URL, catalogs and translations, for example `fr`, `/fr/developers/identity` and `README.fr.md`. Copy each feature catalog from `web/src/messages/en/` into `web/src/messages/fr/` and translate values while preserving keys and placeholders. The language selector reads the registry and the UI falls back to default messages for missing keys.

The assistant reads the document language. The bundled SDK supplies English and Chinese widget labels. For another language, the SDK tries its supported browser preferences and then its own default. To translate the widget itself, use an SDK release that includes that catalog.

Keep the English edition at each unsuffixed Markdown path. For each new language add a sibling such as `api/oauth.fr.md` and `docs/identity.fr.md`, translate the text and point its links to the corresponding editions. Include the new language in the selectors of related documents. Open the localized portal, switch languages within a page, follow its setup links and check both sign-in and return navigation. Run the registered web checks after editing the catalogs. [Web checks](.github/workflows/web.yml)

For work on this repository, run `mise run harness-setup` to bind the installed development tools to the current origin and default branch. [Engineering tools](.chrono-harness/USAGE.md) · [Working rules in English](CLAUDE.en.md) · [OpenChrono plugin](https://github.com/ChronoAIProject/OpenChrono) · [Product requirements](spec/catalog.json)

The [machine file registry](.chrono-harness/FILEMAP.json) records the files in this host.
