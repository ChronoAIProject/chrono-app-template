# Deploy to chrono-cd

**English** · [简体中文](README.zh.md)

GitHub Actions builds and pushes separate Linux amd64 web and API images from your repository. You can create the first deployment locally using your NyxID account. Configure a production environment to deploy later changes on merge. The API image includes the repository's `app.config.json`.

## First deployment

1. Open **Actions → Publish Nyx app → Run workflow** in your repository and choose the branch. Supply `project` and `app`. For a personal app leave `org_id` empty. For an organization app supply its NyxID UUID and sign in as an organization admin. The first app creates its project.
2. Open the successful run's **Summary**. Use the first command block to sign in to NyxID and download this run's `app.json` and `images.patch.json` with the GitHub CLI. You can also download **Artifacts** from the run and unzip them into the directory named in the Summary. Artifacts expire after seven days. [Install the NyxID CLI](https://github.com/ChronoAIProject/NyxID/blob/main/skills/INSTALL.md) · [GitHub CLI](https://cli.github.com/)
3. For private GHCR packages run `nyxid connect github --scope read:packages` and connect a GitHub account with read access to both images. Public packages need no pull credential. The connected credential path requires GitHub credential forwarding on the platform. You can also supply `registry_credential` in a private local copy of the creation request. [Registry credential options](https://github.com/ChronoAIProject/chrono-cd/blob/ea32caa9df85037e598eb231cfd330cc9dca31c9/docs/protocol/api.md)
4. Run the **create** command in the Summary. It submits the full spec with `PUT` and `If-Match:0`. A `409 stale_generation` means you should check the destination. If upgrading your own existing app, run the **update images** command.
5. Open the response's `url`. Use the Summary's status command to check `/status` for `phase: ready`, ready replicas for both services and `route.serving: true`. Read `/api/app` at the same origin to check the deployed name, layout and palette.

Project and app names accept 1–40 lowercase letters, digits and internal hyphens. App names must be unique within a personal or organization scope. The platform reserves some names. Run `nyxid proxy request chrono-cd api/v1/account --output json` to inspect permissions, quota and organization IDs.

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

For a manual update choose the same project, app and organization in **Publish Nyx app**. Download the new artifacts and run the update command. Its `PATCH` changes the two service image references while preserving other environment, resource and service settings. To roll back, apply a previous successful run's `images.patch.json` to the same target while its digests are still available in GHCR.

After an automatic apply, the deployment job allows 60 seconds for startup and reads status once. If the app is still `progressing`, retain the run's artifact. Once rollout completes, rerun the deployment job with that artifact. An already-applied release can be verified without another write.

After a timeout or apply error, inspect the app and `/status` using the paths in the Summary. The app view's `spec.services` gives the intended images. `pods[].app_container.image_id` identifies the running images. Compare them with the two digests from the run before deciding whether another update is needed. [chrono-cd protocol](https://github.com/ChronoAIProject/chrono-cd/blob/ea32caa9df85037e598eb231cfd330cc9dca31c9/docs/protocol/api.md)

## Services

| Service | Public route | Container port | Probe |
| --- | --- | --- | --- |
| web | `/` | 8080 | `/healthz` |
| api | `/api` | 8080 | `/api/healthz` |

chrono-cd uses longest-prefix routing on the app origin. Both containers run as numeric non-root users. The build tags record the Git commit. Deployment uses the exact `@sha256:…` references returned by the push. Service names are normally `<app>-web` and `<app>-api`. Long app names and reserved service prefixes produce short derived names. Use the actual keys in the artifact. [Upstream metaverse deployment](https://github.com/ChronoAIProject/chrono-metaverse/tree/bc8f94b1e3408d65c59ba92bf1a87f7f923ce180/infra/chrono-cd)
