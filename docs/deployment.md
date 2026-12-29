# Deploy your app

**English** · [简体中文](deployment.zh.md)

Use the repository you created from the template. Commit your defaults to the branch you intend to publish. [Quickstart](quickstart.md)

## Publish the web and API images

In your repository, open **Actions → Publish Nyx app → Run workflow** and select the branch. Fill in `project` and `app`. Leave `org_id` blank for a personal app. For an organization app, enter its NyxID organization UUID and use a NyxID account with the organization admin role. From the selected revision, enter the full SHA from `git rev-parse HEAD` as `candidate`. For `base`, use the merge base of that commit and the default branch (`git merge-base HEAD origin/BRANCH`, replacing BRANCH with your default branch). If the result equals HEAD, use the first parent (`git rev-parse HEAD^1`). For the first commit, leave `base` empty and select `initial`.

Open the successful run’s **Summary**. Run its first command block to sign in with the NyxID CLI and download that run’s `app.json` and `images.patch.json` with `gh`. You can also get both files from the run’s **Artifacts**. If the GHCR packages are private, give chrono-cd pull access to both images before creating the app. [CLI setup and private packages](../infra/chrono-cd/README.md#first-deployment)

## Create or update the deployment

- **First deployment.** Run the Summary’s create command (**首次创建**). It sends the full `app.json` with `PUT` and `If-Match:0`. The manifest requests MongoDB and Redis with eviction disabled. Check `redis.enabled` and `max_instances` and wait for `addons.redis.state` to be `ready`. Updates preserve existing bindings. chrono-cd creates the project with its first app.
- **Existing app.** Run **Publish Nyx app** with the same `project`, `app` and `org_id`. In the new run’s Summary, use the update command (**更新已部署应用的两个镜像**). It sends `images.patch.json` with `PATCH` to replace the two service images. [Updates and rollback](../infra/chrono-cd/README.md#updates-and-recovery)

## Verify the running app

Keep the create or update response and its `generation`. Run the Summary’s status command, then read the same app again using the app path from the Summary with a GET. Check the project, app, owner and generation against the response. The status response alone does not identify the generation. Require `phase: ready` and `route.serving: true`.

Check Web and API separately against the app’s service specifications.

- For fixed capacity, the observed `replicas` must equal the configured count (default 1).
- For autoscaling, require `autoscaler.found: true` and matching minimum and maximum counts. CPU HPA omits `engine`. A custom metric requires `engine: keda`. The controller’s `desired_replicas` must be in range and the observed count must reach that target. **Two ready replicas cannot satisfy a target of five.**

For each service, require `phase: ready`. The `ready` and `updated` counts and the number of ready Pods must each reach the observed replica count. Check every ready Pod’s `app_container.image_id` against its service digest in `images.patch.json`. Wait for any retiring or unready API Pod to exit or become ready. Open `/api/app` at the response’s `url` and check the published `name`, `layout` and `theme`.

If a required observation is missing, keep the original artifacts and generation. After a completion signal, [verify that generation without repeating the write](../infra/chrono-cd/README.md#updates-and-recovery). If the generation changed, stop and identify the newer rollout.

## Deploy on merge

After the first deployment, configure `CD_PROJECT`, `CD_APP` and, for an organization app, `CD_ORG` to match the existing destination. Set `CHRONO_CD_API_KEY` in the GitHub `production` environment. When release inputs change on the default branch, Actions publishes and verifies both images. Open **Deployments → production → View deployment** or find the verified URL, generation and revision in the run’s **Summary**. [Branch rules and scoped credential setup](../infra/chrono-cd/README.md#enable-continuous-deployment)

## Compare route latency over a time window

The API uses a monotonic clock to measure milliseconds from entry into Axum middleware until the handler produces a response. Nginx measures seconds through the end of a web request, including time spent sending data to a slow client. The API groups requests by route template and uses `unmatched` for unknown paths. The web groups are `page`, `asset` and `api`. Successful probes produce no samples at the default log level.

In a signed-in NyxID CLI, set the deployed `CD_PROJECT` and `CD_APP`, plus `CD_ORG` for an organization. Set `API_SERVICE` and `WEB_SERVICE` from the service list in the status response. Set `START` and `END` to UTC timestamps bounding the same window, for example `2026-12-08T17:00:00Z` and `2026-12-08T19:00:00Z`. Historical logs are retained for 90 days. Each query can cover up to 31 days.

```sh
base="api/v1/projects/$CD_PROJECT/apps/$CD_APP"
scope=${CD_ORG:+org_id=$CD_ORG}
nyxid proxy request chrono-cd "$base/status?$scope" --output json | jq '.services | keys'

latency() {
  service=$1 prefix=$2 unit=$3
  q=$(jq -nr --arg p "$prefix" --arg f "${prefix}duration_${unit}" '
    "* | unpack_json | filter \($p)event:=\"http_request\" AND \($f):* | stats by (\($p)route, \($p)status) count() as samples, sum(\($f)) as total, avg(\($f)) as mean, quantile(0.50, \($f)) as p50, quantile(0.95, \($f)) as p95, max(\($f)) as max | sort by (total desc)" | @uri')
  nyxid proxy request chrono-cd "$base/telemetry/logs?service=$service&start=$START&end=$END&limit=10000&query=$q&$scope" --output json |
    jq --arg unit "$unit" '{start,end,unit:$unit,truncated,groups:.lines}'
}
latency "$API_SERVICE" fields. ms
latency "$WEB_SERVICE" '' s
```

Each row combines samples across replicas for one route and response status. Rows are ordered by cumulative time (`total`). Read the sample count (`samples`), average (`mean`), median (`p50`), tail latency (`p95`) and maximum together. Keep service, units, window length and status fixed when comparing periods. An empty result has no matching samples. If `truncated` is true, narrow the window or filter by route to retrieve the missing groups.
