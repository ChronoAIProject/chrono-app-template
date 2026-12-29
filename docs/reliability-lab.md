# Check recovery and capacity on a local cluster

**English** · [简体中文](reliability-lab.zh.md) · [Acceptance criteria](../spec/catalog.json)

Template maintainers can interrupt a service under load, inspect the responses and read back writes after a restart, all on one candidate revision. This guide describes the procedure and acceptance criteria. See [roadmap #293](https://github.com/ChronoAIProject/chrono-app-template/issues/293) and the evidence index below for individual run results.

## First run

For everyday development, keep using `mise run app-dev`, `mise run app-dev check` and `mise run app-dev down`. The lab requires an explicit `lab-` action. Updating the template or starting the API does not create a lab cluster, provision test accounts or start traffic.

1. Use macOS on Apple Silicon with mise, the repository's Rust 1.97.0 toolchain, Colima, Docker with Buildx, OpenSSL 3, jq, curl and the system lockf, lsof and shasum utilities. The first downloads of tools, dependencies and images require network access.
2. Allow 70 GiB of free disk space and reserve loopback ports `26443` and `28443`. The reference host has 96 GiB of RAM. The default VM gets 16 virtual CPUs, 48 GiB of RAM and a 60 GiB disk. Leave capacity for the host load generator and record competing workloads.
3. Commit the candidate and run the following commands at the repository root. Images are built from the current Git commit. The scripts and host Rust client come from the worktree. Keep those inputs aligned for acceptance.

```sh
mise run app-dev lab-selftest
mise run app-dev lab-up
mise run app-dev lab-steady
```

Kubernetes can retain the previous `Ready` condition across a VM restart. `lab-up` and `lab-cluster` wait for two new lease updates per node during a single container start on the control plane and all three workers before checking readiness. If updates are missing after 180 seconds, preserve the cluster and inspect node networking and k3s logs.

`lab-selftest` uses offline command mocks to check target selection, identity material, network outcomes and storage receipts. `lab-up` starts the dedicated cluster, builds and imports optimized images, provisions storage, synthetic threads, identity, apps and autoscaling, checks two accounts and obtains a load session. `lab-steady` schedules 480 operations by default. In the printed results directory, check the `stage`, `discussion` and final `result` events. This first run covers one short workload.

When you finish the selected exercises, stop the dedicated Colima instance. Its data disk and identity material persist.

```sh
mise run app-dev lab-down
```

## Isolation and credentials

```text
Host Rust client -> 127.0.0.1:28443 -> Traefik
    |                                    |-- app.test -> Web / HAProxy -> API
    |                                    |                              |-- chrono_app / MongoDB
    |                                    |                              +-- Redis / single-use claims
    |                                    +-- nyxid.test -> lab NyxID -> nyxid database
    +-> schedule, replies, private thread read-back -> stage verdict
Lab kubeconfig -> 127.0.0.1:26443 -> one control plane and three workers
```

- Worktrees of the same repository share `chrono-app/reliability/` in the Git common directory. Every lab action except the offline self-test takes an exclusive `run.lock`. Leave the active run in place on contention. Daily Compose uses separate state.
- The [cluster entrypoint](../infra/local/lab/lab.sh) checks SHA-256 digests for k3d 5.9.0 and kubectl 1.35.0. It checks ownership, selects the dedicated Docker socket and verifies the `k3d-chrono-app-lab` context, namespace UID and `lab=chrono-app` label. Colima profile, cluster and namespace all use `chrono-app-lab`. The script leaves default Docker and Kubernetes contexts intact and mounts no host directories.
- HTTPS clients pin `app.test` and `nyxid.test` to loopback and trust only the lab CA. The lab API image uses `lab-ca`. Leave the system keychain and hosts file unchanged. Initial setup requires an empty lab identity database and no existing identity material. Provision both synthetic users only in the new isolated service. Never import credentials from another environment.
- The CA private key stays on the host under `identity/`. Site certificates last seven days. Rotate with `lab-identity`, then run `lab-identity-check` and `lab-session`. Renewal requires the same account and a new cookie. Keep `session.json`, private keys, account files, environment configuration, kubeconfig, database backups and unredacted logs out of console output and uploads.

## Choose exercises for a change

Append each action below to `mise run app-dev`. Run them one at a time. To resume an interrupted deployment, follow the first table in order from the affected step. Building alone leaves the running replicas unchanged.

| Action | What to check |
| --- | --- |
| `lab-cluster` | One control plane and three workers are ready, metrics are available and the namespace belongs to this lab. |
| `lab-build` | Build API and Web from a fixed commit, import into the lab and save the revision, image tags and configuration digests in `images.json`. |
| `lab-storage` | The three-member MongoDB replica set, Redis, Sentinel and writer routing are available. |
| `lab-seed` | Insert 10,000 synthetic public threads marked `labFixture=threads-v1` into `chrono_app.discussionThreads`. A complete set is reused. A partial import stops the step for diagnosis. The newest fixture is `Lab thread 10000` with ID `000000000000000000002710`. |
| `lab-identity` | Check existing keys or bootstrap a fresh identity, then deploy local NyxID, the apps, ingress and autoscaling controllers. |
| `lab-identity-check` | Reject the wrong CA and hostname. Verify that each ready API replica can read the first user's private thread and the second user gets 404. Deletion returns 204. The second user remains signed in after the first signs out. |
| `lab-session` | Issue a workload session for the second synthetic account. |

| Action | Workload and acceptance criteria |
| --- | --- |
| `lab-contracts` | Forward loopback ports to a temporary Pod with independent MongoDB and a standalone Redis primary. Check single-use claims, missing replica persistence acknowledgments, signatures, shared Summer clients, shipping label admission, recovery of a print receipt after interruption, an in-flight ACK failure, reader failure and reconciliation of 32 queued jobs. Each selected test must actually run. |
| `lab-storage-check` | Confirm a journaled majority write and unique index after a MongoDB election, then restore the backup into an empty instance and verify both. Redis must confirm local and at least one replica AOF flush within two seconds. Pause the old primary for 20 seconds, check the role change and verify that a duplicate claim fails. |
| `lab-steady` | 16 operations/s for 30 seconds. Check the operation mix and the write receipt. |
| `lab-step` | 32, 64 and 128 operations/s for 30 seconds each. Compare actual sends, good throughput and tail latency by stage. |
| `lab-spike` | 64, 256 and 64 operations/s for 20 seconds each. Check errors and missed arrivals during and after the peak. |
| `lab-soak` | 16 operations/s for 28,800 continuous seconds, or 460,800 scheduled operations. Capture resource usage and renew the same account's session every five minutes. |
| `lab-fault`, `lab-rollout` | 32 operations/s for 60 seconds. After the first healthy window, replace one API Pod or roll all API replicas. Verify that old UIDs leave and replacements become ready. |
| `lab-migration` | 32 operations/s for 60 seconds. Remove the derived `commentCount` only on the lab's 10,000 synthetic threads with empty comment arrays. After replacing one API Pod, the lab script restores the field from the array length and checks that all 10,000 counts are zero. Production API startup performs no such rewrite. |
| `lab-websocket` | 12 subscriptions for 120 seconds. Roll the API after all subscriptions are ready. Verify restart close code 1012, reconnection and a valid current connection count on each socket. Each connection has three reconnect attempts. The count is local to a replica and may change on reconnect. |
| `lab-network` | Use a temporary probe for 300 ms latency, connection reset, CPU throttling and combined latency with throttling. Check the injection result and responses or throttle counters. After each reversal, require three consecutive reads of the designated public thread, each under one second. |
| `lab-overload` | Send 16 concurrent reads to an isolated API with an eight-connection MongoDB pool. Verify health during the batch and the observed delay. Separately check the one-second client deadline under three seconds of backend delay and `503 database_unavailable` after disconnecting the storage proxy. Require three consecutive reads under one second each after recovery. |
| `lab-node` | 16 operations/s for 120 seconds. Restart only the dedicated worker that hosts both an API replica and the MongoDB primary. Check container identity and start time, storage roles, recovery and errors during the interruption. |
| `lab-scale` | 800 operations/s for 150 seconds. Target 60% of requested CPU, with 3–10 API replicas and 2–10 Web replicas. Record both replica counts. Verify more than three API replicas become ready and that the count returns to three after load ends. |

The four workload profiles accept `LAB_RPS` for the base rate (1–5000) and `LAB_SECONDS` for the duration of each stage (1–86400). Step uses multipliers of 1, 2 and 4. Spike uses 1, 4 and 1. Fault exercises have their own fixed parameters. The following command exercises only the first minute of the soak path.

```sh
LAB_RPS=16 LAB_SECONDS=60 mise run app-dev lab-soak
```

**Full endurance acceptance** requires clearing both overrides, keeping power, disk and the same account available, and completing the default eight hours continuously. Check every workload window, renewals, resource samples, final reconciliation and exit status. Report shortened, stitched or interrupted runs separately. The full roadmap also requires separate storage, contract, fault and scaling exercises.

## Run just the contract checks

For claims, signatures, shared clients and shipping recovery, start only the dedicated cluster. These steps use a temporary [storage Pod](../infra/local/lab/contracts.yaml) and need no site deployment, identity provisioning or load session.

```sh
mise run app-dev lab-selftest
mise run app-dev lab-cluster
mise run app-dev lab-contracts
mise run app-dev lab-down
```

The offline self-test simulates a wrong Git source, mismatched revision, timeout, failed test and empty filter. The cluster run exercises real loopback ports and storage.

Before creating the Pod, [lab-contracts](../infra/local/lab/contracts.sh) uses [Cargo metadata](../infra/local/lab/runtime.sh) with `--locked` on [the API manifest](../api/Cargo.toml). It matches the official `ChronoAIProject/chrono-app-runtime` Git URL and full `rev` against the lock and the revision in Cargo’s checkout. It then precompiles the API and the library’s `summer_jobs` example with their respective locks, outside the assertion expiry window. Check `prepare.log` for the version, commit and build output. A missing dependency, changed tracked source or mismatched revision stops the run. Restore the matching manifest and lock or access to that exact revision before retrying.

In the printed `results/contracts.*` directory, check `revision`, `worktree`, the five pairs of `.log` and `.exit` files (`mongo`, `redis`, `authenticated`, `clients`, `summer_jobs`) and the final `exit` after cleanup. Each command must exit zero and report one success with the exact test name, including `application_job_recovery` for shipping. An empty filter can leave the command’s `.exit` at zero while the run fails. Retain failed runs for diagnosis. The lab reuses `.chrono-harness/state/lab-load/cargo` for the shipping build. When removing evidence after review, leave the shared Cargo checkout intact.

In `summer_jobs.log`, follow shipment 42 from HTTP 202 through `Unknown` to `Completed` with its original print receipt. Expect `interrupted pending=1` followed by `shipment=42 labels=1 pending=0`. Check both `ack=failed` records, including `read_failure=true` while running, and the final `backlog=32 effects=32 pending=0`. The local Redis primary uses append-only persistence (AOF) without a replica. CI additionally supplies separate brokers for admission refusal and missing AOF.

## Read the evidence

Locate the Git common directory with `git rev-parse --path-format=absolute --git-common-dir`. Under `chrono-app/reliability/`, use the exact directory printed by the current command.

| Scope | Evidence and decision |
| --- | --- |
| [#294 Identity and storage](https://github.com/ChronoAIProject/chrono-app-template/issues/294) | Record identity check status codes and replica counts. `storage_*` holds backups, elections, AOF receipts, duplicate claims and cleanup. `results/contracts.*` contains per-test logs and exit codes. |
| [#295 Workload and reconciliation](https://github.com/ChronoAIProject/chrono-app-template/issues/295) | In `results/<profile>.*`, `revision`, `images.json` and `checksum` identify the build and client. Review `start`, `window`, `stage`, `discussion` and `result` in `results.jsonl` for each stage's plan, outcomes and read-back. Compare with `exit`. |
| [#296 Faults and recovery](https://github.com/ChronoAIProject/chrono-app-template/issues/296) | Align `trigger`, `observed`, `before`, `after`, `load.jsonl` and `timeline`. Network probes also save injection, individual responses, reversal and cleanup. For node restarts, inspect `listeners`, `restart`, `ingress.log`, `router.log`, `election.log` and `recovery.json`. |

The [load client](../infra/local/lab/load/src/main.rs) schedules arrivals against a monotonic clock. It allows 512 operations in flight and checks a 25 ms lateness budget before enqueue and again before sending. Only slot zero in each stage attempts to create a uniquely titled private thread. The mix includes app configuration, health, public threads, the designated fixture, the personal list, anonymous access denial and WebSocket first frames. After each stage, the same account pages through its threads and checks the matching detail for uniqueness, ID, content, ownership and visibility.

- `planned` counts scheduled operations, `sent` counts dispatches and `unsent` is the difference. `completed` counts responses. `good` also checks expected status and content, including the intentional 401. `unknown` means there was no conclusive response. Keep denominators with error rates.
- `good_rps` measures valid operations per second. P50, P95 and P99 use nearest rank across sent operations with durations rounded up to milliseconds. Completed windows are reported at ten-second boundaries within a stage. The stage total includes the final interval and all outstanding results.
- `first_error` gives the first observed route, category and status when available. `first_miss` includes the zero-based `slot` and in-flight count `pending`. `wake_lag_ns`, `prepare_ns`, `queue_ns` and `lag_ns` describe wake-up delay, preparation, queueing and total lateness at the decision. These intervals can overlap. Do not add them.
- Client exit 0 means the workload and applicable reconciliation succeeded, 1 indicates an observed failure and 2 indicates insufficient input or evidence. External commands retain their own errors. A missing final result, an untriggered fault or a short run leaves the corresponding acceptance item open.

## Recover and clean up

Before creating storage, `lab-storage` and `lab-up` check for the MongoDB StatefulSet, the three volume claims and the lab root ConfigMap. If any exists, startup looks for a primary in the existing replica set. All three processes can accept connections while the set has no primary. After an interrupted first start, a failed election or a disk error, preserve the volumes, configuration and keys. Check the original backups and replica set before restoring matching data. Do not delete claims or reinitialize old volumes. Only a first deployment with an unconfigured listener can send an initialization request, once.

1. **Preserve the first failure.** Check the revision, image inputs, running digests and replica readiness. Rebuild changed inputs and repeat deployment and identity checks in order. If the lock is held, a UID changed, certificates differ or identity files are missing, preserve the state and confirm ownership. Restore matching material from the original backup. Do not remove locks, replace recorded UIDs or install new keys over an existing database.
2. **Resolve uncertain writes first.** The client has a 22-second deadline for each request and a separate 22 seconds for read-back. If a reply is lost, look up the stage title under the original account. Never blindly retry a POST. One matching record without a successful receipt still leaves the write unconfirmed. Preserve incomplete imports or interrupted migrations and inspect the fixture marker and affected fields. `lab-seed` counts public fixtures and cannot verify restored derived fields. Once you have confirmed that the original 10,000 synthetic threads still have empty comment arrays, rerun `lab-migration`. It fills any missing counts before repeating the exercise. Compare `preflight`, `fixture`, `migration` and `restored`.
3. **Assess the outage and recovery separately.** The node exercise checks the three full windows ending at 90, 100 and 110 seconds. Each needs at least 144 sends, all valid, and the write must reconcile. Keep the overall exit code and interruption errors. All four nodes share a VM, kernel, memory and physical disk. Their resources cannot be added together. The results establish neither cross-region recovery nor a production throughput ceiling.
4. **Check resource release.** Confirm that the load client and port-forwarding processes exited. Check Pod UIDs for temporary probes, contract services and the restore target, and verify removal of the temporary storage database. Network probes have a 240-second lifetime and the Redis pause expires automatically. Check actual state after any interruption. `lab-down` stops the instance and retains data.
5. **Limit retention.** Share only redacted revisions, isolation identifiers, inputs, counts, fault timelines, recovery and cleanup results. Once acceptance and investigation are complete, verify ownership, locks and remaining users before clearing this run's temporary reports and backups. Load-created private threads remain in the lab database. To retire the lab, stop its dedicated instance and confirm that no worktree depends on it. Retire the associated disk and matching identity material together, keeping sanitized summaries and regression cases.
