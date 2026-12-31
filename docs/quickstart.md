# Quickstart

**English** · [简体中文](quickstart.zh.md)

## Create and run your app

For iOS or Android only, [generate a standalone app](../mobile/README.md) and edit `App.tsx` in the new directory. The steps below run the web app and API.

1. On GitHub, choose **Use this template → Create a new repository**. Clone the repository you created. [Use this template](https://github.com/ChronoAIProject/chrono-app-template/generate)
2. Install the local prerequisites and start Docker. From the root of your new repository, run the registered development task. [Local setup and database options](../README.md#run-your-own-app)

   ```sh
   mise trust
   mise run app-dev
   ```

3. Open <http://localhost:5173/en/>. On the same origin, <http://localhost:5173/api/app> should return JSON with `name` set to `Chrono Studio`, `layout` to `workspace` and `theme` to `nyx` for a fresh copy of the template.

## Preview and save your defaults

1. Choose **Interface studio** in the local portal. Set the public name, layout and palette. Choose [optional modules](workspace.md), then check **Desktop preview** and **Mobile preview**. The browser keeps your draft. [Layout and palette options](../README.md#choose-a-layout-and-palette)
2. Use **Undo** or **Reset** to revise the draft. Inspect the JSON, select **Export config** and replace the root `app.config.json` with the download. [Agent tasks](reports.md) also requires an organization and explicit grants.
3. Run `mise run app-dev` again so the API reads the new file. Reload the home page and `/api/app` to verify the saved `name`, `layout`, `theme` and any `modules` flags. Commit `app.config.json` when they match.

## Build your home page

Set your own app name and check it in the sidebar, on Home and in Studio. Replace the resource links in [AppPage.tsx](../web/src/AppPage.tsx) with your first action. Home and the Studio preview use the same component. Edit the labels in [en/app.json](../web/src/messages/en/app.json) and [zh/app.json](../web/src/messages/zh/app.json). The sidebar lives in [WorkspaceNavigation.tsx](../web/src/WorkspaceNavigation.tsx) and routes in [locale.ts](../web/src/locale.ts). Optional modules start disabled.

If you want others to create projects from your repository, enable **Template repository** on GitHub. Set `TEMPLATE_REPOSITORY=owner/repository` when starting Vite or as a web Docker build argument. This changes the creation links independently of `SOURCE_REPOSITORY`.

## Check and stop your local app

You can finish locally without deployment access. Run `mise run app-dev check` from the repository root. Both local accounts should start authorization on replica A, complete the callback on B and read the session on C. Signing out of one should leave the other signed in. Check that `requests` and `success` both equal 120 and `p95_ms` is below 1000. The final message should confirm HTTP and WebSocket checks before, during and after replica B’s outage.

Run `mise run app-dev down` to stop the containers. The databases and keys are kept for your next `mise run app-dev`.

For an existing app, use its lockfiles to find the [Assistant SDK and tool permissions](identity.md) or the [event library and recovery example](architecture.md). If you have deployment access, publish the branch containing your saved defaults. The API image includes that configuration. Use the [deployment guide](deployment.md) to find the app URL, check readiness and roll back if needed.

## Develop with AI agents

Run `mise run harness-setup` at the repository root to bind the Chrono Harness tools. Install the [OpenChrono](https://github.com/ChronoAIProject/OpenChrono) plugin in your coding agent to use its engineering guides and workflows.

| Agent harness | Install command |
| --- | --- |
| Codex | `codex plugin marketplace add ChronoAIProject/OpenChrono` then `codex plugin add openchrono@openchrono` |
| Claude Code | `/plugin install openchrono --marketplace ChronoAIProject/OpenChrono` |
| Antigravity (`agy`) | `agy plugin install https://github.com/ChronoAIProject/OpenChrono` |

For workflows that call `openchrono`, [install the CLI separately](https://github.com/ChronoAIProject/OpenChrono/blob/06d2d91a342a1421549fe01bf308ee3a5a49ea5a/README.md#install-the-plugin-and-released-cli) and check `mise exec -- openchrono --version`. The repository's [registered checks](../.chrono-harness/projects.json) determine which backend gates run in CI.

Pair OpenChrono with this repository's root [working rules](../CLAUDE.en.md) and local [application frameworks skill](../.agents/skills/app-frameworks/SKILL.md) when choosing runtime contracts and verifying changes.
