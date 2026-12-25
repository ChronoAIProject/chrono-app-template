# Quickstart

**English** · [简体中文](quickstart.zh.md)

## Create and run your app

1. On GitHub, choose **Use this template → Create a new repository**. Clone the repository you created. [Use this template](https://github.com/ChronoAIProject/chrono-app-template/generate)
2. Install the local prerequisites and start Docker. From the root of your new repository, run the registered development task. [Local setup and database options](../README.md#run-your-own-app)

   ```sh
   mise trust
   mise run app-dev
   ```

3. Open <http://localhost:5173/en/>. On the same origin, <http://localhost:5173/api/app> should return JSON with `name` set to `Chrono Studio`, `layout` to `workspace` and `theme` to `nyx` for a fresh copy of the template.

## Preview and save your defaults

1. Choose **Interface studio** in the local portal. Pick a layout and palette, then check **Desktop preview** and **Mobile preview**. The browser keeps your draft. [Layout and palette options](../README.md#choose-a-layout-and-palette)
2. Select **Export config**. Replace the repository’s root `app.config.json` with the download and set `name` to your app’s display name.
3. Run `mise run app-dev` again so the API reads the new file. Reload the home page and `/api/app` to verify the saved `name`, `layout` and `theme`. Commit `app.config.json` when they match.

## Check and stop your local app

You can finish locally without deployment access. Run `mise run app-dev check` from the repository root. Both local accounts should start authorization on replica A, complete the callback on B and read the session on C. Signing out of one should leave the other signed in. Check that `requests` and `success` both equal 120 and `p95_ms` is below 1000. The final message should confirm HTTP and WebSocket checks before, during and after replica B’s outage.

Run `mise run app-dev down` to stop the containers. The databases and keys are kept for your next `mise run app-dev`.

For an existing app, use its lockfiles to find the [Assistant SDK and tool permissions](identity.md) or the [event library and recovery example](architecture.md). If you have deployment access, publish the branch containing your saved defaults. The API image includes that configuration. Use the [deployment guide](deployment.md) to find the app URL, check readiness and roll back if needed.
