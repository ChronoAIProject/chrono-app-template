# Deploy to chrono-cd

**English** · [简体中文](README.zh.md)

GitHub Actions builds and pushes separate Linux amd64 web and API images from your repository. You can create the first deployment locally using your NyxID account. Configure a production environment to deploy later changes on merge. The API image includes the repository's `app.config.json`.

The [production](../../api/Dockerfile) and [local development](../local/api.Dockerfile) builds resolve [chrono-app-runtime](https://github.com/ChronoAIProject/chrono-app-runtime/tree/52d947849e89f43cd702556e1184dd4afe92a28c) from the [API manifest](../../api/Cargo.toml) and [lockfile](../../api/Cargo.lock). On a cold build, Cargo needs access to the public Git revision. Both builds work without a separate library checkout or local copies of the examples. A dependency upgrade leaves existing MongoDB and Redis bindings in place.

## First deployment

1. Open **Actions → Publish Nyx app → Run workflow** in your repository and choose the branch. Supply `project` and `app`. For a personal app leave `org_id` empty. For an organization app supply its NyxID UUID and sign in as an organization admin. The first app creates its project. From the selected revision, enter the full SHA from `git rev-parse HEAD` as `candidate`. For `base`, use the merge base of that commit and the default branch (`git merge-base HEAD origin/BRANCH`, replacing BRANCH with your default branch). If the result equals HEAD, use the first parent (`git rev-parse HEAD^1`). For the first commit, leave `base` empty and select `initial`.
2. Open the successful run's **Summary**. Use the first command block to sign in to NyxID and download this run's `app.json` and `images.patch.json` with the GitHub CLI. You can also download **Artifacts** from the run and unzip them into the directory named in the Summary. Artifacts expire after seven days. [Install the NyxID CLI](https://github.com/ChronoAIProject/NyxID/blob/main/skills/INSTALL.md) · [GitHub CLI](https://cli.github.com/)
3. For private GHCR packages run `nyxid connect github --scope read:packages` and connect a GitHub account with read access to both images. Public packages need no pull credential. The connected credential path requires GitHub credential forwarding on the platform. You can also supply `registry_credential` in a private local copy of the creation request.
4. Run the **create** command in the Summary. It submits the full spec with `PUT` and `If-Match:0`. A `409 stale_generation` means you should check the destination. If upgrading your own existing app, run the **update images** command.
5. Keep the response and [verify the running app](../../docs/deployment.md#verify-the-running-app). Check the same generation, route, replica targets, ready Pods and image digests for Web and API. Open the response's `url` and check `/api/app` at the same origin.

Project and app names accept 1–40 lowercase letters, digits and internal hyphens. App names must be unique within a personal or organization scope. The platform reserves some names. Run `nyxid proxy request chrono-cd api/v1/account --output json` to inspect permissions, quota and organization IDs.

## Proxy identity event storage

All API replicas use the same Redis or MongoDB store for one-use assertions. Roll out the bridge image, verify that every API pod runs that digest and wait for outstanding assertions to expire before releasing the keyed image. Use the same bridge and expiry window when returning to the journal version. [Upgrade procedure](../../api/README.md#assertion-recovery)

## Redis

First creation requires `redis.enabled`, instance quota and platform capacity. Redis uses `noeviction`. The API receives `REDIS_URL` and `REDIS_CA_FILE`. Check grants and limits on refusal. When provisioning is pending, check `addons.redis.state` and verify the same generation read-only. Keep existing resources on update. Confirm [queue durability requirements](https://github.com/ChronoAIProject/chrono-app-runtime/blob/52d947849e89f43cd702556e1184dd4afe92a28c/README.md) separately.

## MongoDB

The creation manifest requests the managed `mongodb` add-on. chrono-cd provisions a database and a database-scoped user for the app, then injects the connection URI and database name into the API container as `MONGODB_URI` and `MONGODB_DATABASE`. These values do not need to be copied into GitHub. The web container communicates with the API over HTTP.

For an existing installation created before MongoDB was enabled, set `CD_APP_PATH` to the app request path in your release Summary, including any organization query. Set `API_SERVICE` to the name of its service with route `/api`. In Bash, use your logged-in NyxID owner account to add the binding once:

```bash
(
  set -euo pipefail
  generation=$(nyxid proxy request chrono-cd "$CD_APP_PATH" --output json | jq -er '.generation')
  jq -n --arg api "$API_SERVICE" '{
    addons: {mongodb: {}},
    services: {($api): {addon_env: {mongodb: {uri: "MONGODB_URI", database: "MONGODB_DATABASE"}}}}
  }' | nyxid proxy request chrono-cd "$CD_APP_PATH" --method PATCH \
    --header "If-Match:$generation" --data - --output json |
    jq -e '.addons.mongodb | {database, provisioned_at}'
)
```

Refresh any existing deployment key's scope from the updated spec, then publish the API. Ordinary image updates retain the add-on and its data. The app view reports `addons.mongodb.database` and `provisioned_at`. The built-in rotation endpoint changes the database credential and rolls services using it. Deleting an app releases its scoped database user. The explicit deletion option `purge=true` also drops that app's data. If first creation returns a capacity-related `409 conflict`, check the platform's add-on capacity with its operator. [Deployment key scopes](credentials.md)

For local development, `mise run app-dev` starts a project-specific Compose stack. A single-member MongoDB 7.0.34 replica set holds separate app and local NyxID databases. Redis 8.6.2 uses AOF. Vite on 5173 rotates connections across 3001 through 3003. The APIs share the issuer’s loopback namespace, so the browser and APIs use the same issuer on 13921. Only connection failures before sending can fail over. NyxID UI uses 3000. Published ports are loopback-only.

Image and volume names derive from the Git common directory path. Worktrees share state, so run one stack at a time. Use a local Docker context. To pin one, put its name on one line in `chrono-app/dev-cluster/context` under the Git common directory. Keep that directory’s secrets with its volumes. Keep staging and production data separate.

Before merging changes to identity, concurrency or recovery, run `mise run app-dev check`. Record the revision, measurements and recovery results. The check provisions local users, starts authorization on A, handles the callback on B and reads the session on C. Logging out one user must preserve the other. All 120 configuration reads at concurrency 12 must succeed with P95 under one second. HTTP and the first live frame must work before, during and after B stops. Run `mise run app-dev down` to stop the stack and keep data.

## Enable continuous deployment

Complete the first deployment, then configure these settings in your generated repository.

| GitHub setting | Value |
| --- | --- |
| Settings → Rules → Rulesets | Target the default branch. Require pull requests and the GitHub Actions status check `check`. Run one PR to make the check available in the picker. |
| Settings → Environments → production | Restrict deployment branches/tags to your default branch. Add `CHRONO_CD_API_KEY` as an environment secret. [Create and scope the key](credentials.md) |
| Settings → Secrets and variables → Actions → Variables | Add repository variables `CD_PROJECT` and `CD_APP`. Add `CD_ORG` for an organization app. Match the first deployment's destination. |

Every PR gets a `check` covering the affected components and harness setup. Changes to release inputs on the default branch run the application and deployment checks, then publish both images to GHCR. The production job reads the creation artifact from the same run, checks for newer releases under the deployment lock and updates against the current generation. **Deployments → production → View deployment** opens the verified site. The Summary includes its URL and version.

The template repository deploys its default branch `dev` to the ChronoAI organization's `apps / chrono-app-starter`. Each new repository configures its own target, credentials and rules. [Live example](https://chrono-app-starter-chronoai.apps.nyxid.ai/en/) · [Release workflow](../../.github/workflows/publish.yml)

## Updates and recovery

For a manual update choose the same project, app and organization in **Publish Nyx app**. Download the new artifacts and run the update command. Its `PATCH` updates both images and, for an organization deployment, sets the API’s `NYXID_ORG_ID` to the selected owner. Other environment, resource and service settings are preserved. To roll back, apply a previous successful run's `images.patch.json` to the same target while its digests are still available in GHCR.

After chrono-cd accepts the write, the job records the generation, waits eight minutes, and reads cluster status once. An ongoing rollout or a draining API pod leaves verification pending. When you receive a completion signal, download `app.json` from the original run. From the same commit and deployment environment, run `CD_VERIFY_GENERATION=N cargo +1.97.0 run --quiet --locked --manifest-path infra/chrono-cd/Cargo.toml -- deploy app.json` with the generation from the log. This read-only command stops if the generation has changed or the live images differ from the artifact.

After a timeout or apply error, inspect the app and `/status` using the paths in the Summary. The app view's `spec.services` gives the intended images. `pods[].app_container.image_id` identifies the running images. Compare them with the two digests from the run before deciding whether another update is needed.

## Services

| Service | Public route | Container port | Probe |
| --- | --- | --- | --- |
| web | `/` | 8080 | `/healthz` |
| api | `/api` | 8080 | `/api/healthz` |

chrono-cd uses longest-prefix routing on the app origin. Both containers run as numeric non-root users. The build tags record the Git commit. Deployment uses the exact `@sha256:…` references returned by the push. Service names are normally `<app>-web` and `<app>-api`. Long app names and reserved service prefixes produce short derived names. Use the actual keys in the artifact.

### Verified deployment decisions

The native deployment and credential-scope commands call the Rust policy functions directly. The registered check proves their contracts with strict Verus and uses Rust behavior tests for I/O and recovery.

The contracts cover the target app, project and owner, accepted positive generation, explicit missing-app response, whether a write is necessary for the web and API image observations, the next generation and final readback. Rollout acceptance checks the route, desired replica count, counts of ready and updated replicas, and digest observations for all ready pods. The scope command uses the same identity predicate and checks for one bound service and one uniquely identified matching operation. The Rust adapter supplies the decoded HTTP fields, image-string comparisons, service enumeration and request bodies. Fixtures exercise those adapters. Registry provenance, the deployment provider, the Kubernetes observations, Rust code generation and the operating system are external assumptions.
