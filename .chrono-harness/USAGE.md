# Engineering tools for template maintainers

**English** · [简体中文](USAGE.zh.md)

Run `mise trust` and `mise run harness-setup` from the repository root. Each setup and each clean CI job that needs harness tools selects the latest public stable releases for its commands. The installer checks both platform digests and verifies the installed binary. Rust and Verus stay paired in the [mise recipe](../.config/mise/conf.d/chrono-harness.toml). Use `mise current` to see installed versions. A later job can select a newer release.

If release lookup or verification fails, installation stops and retains the last successful selection. Resolve the error and rerun setup. To restore the committed tool versions, update the saved channel to `pinned` with Copier as shown below and rerun setup. Updating the Copier template remains a separate step.

## Open the first configuration PR

After setup in a new repository with a single parentless commit, create its first integration worktree from the remote default branch.

```sh
mise exec -- chrono-worktree start --host-root . --config .chrono-harness/worktree.json --kind integration --name first-setup --path ../first-setup
cd ../first-setup
mise trust
mise run harness-setup
```

Commit the generated host configuration in that worktree and open the PR against the repository's default branch. After the first commit gains a successor, worktree creation follows the registered workflow target.

## Update the upstream template

The application adopts published Copier versions through `template-answers.yml`. [Official Copier releases](https://github.com/chrono-harness/chrono-harness-copier/releases)

Start an integration branch from the latest application `dev` and substitute the exact stable tag selected for the update. Resolve managed files against the old release, the new release and the host. Keep the host’s repository binding, registered `check`, translations, and npm and Cargo dependency updates.

```sh
uvx --from copier==9.19.1 copier update --defaults --vcs-ref v0.2.10 \
  --answers-file .chrono-harness/template-answers.yml
mise run harness-setup
```

## Save tool versions

After initial setup, update a clean checkout with Copier. This example selects preview releases for the repository, the latest stable `chrono-pr` and exactly `v0.1.0` of `chrono-diagnostics`.

```sh
uvx --from copier==9.19.1 copier update --defaults --vcs-ref :current: \
  --answers-file .chrono-harness/template-answers.yml \
  -d tool_install_channels=preview \
  -d 'tool_versions={"chrono-pr":"stable","chrono-diagnostics":"v0.1.0"}'
mise run harness-setup
```

Commit the updated answers and generated files together. Clean CI uses the same installer and channel selection. Keys in `tool_versions` are executable names. Values can be `stable`, `preview` or an exact tag. The repository-wide `tool_install_channels` also accepts `pinned` to use the fixed recipe. [Pinned tool configuration](../.config/mise/conf.d/chrono-harness.toml)

Set `CHRONO_TOOL_CHANNEL=preview` for a single `mise run harness-setup` to temporarily select previews for all selected organization tools. The next normal run uses the saved channels. This override also accepts `stable` or an exact tag available for every selected tool. Inspect installed versions with `mise current`. To disable a tool, set e.g. `disable_tools = ["http:chrono-cache"]` in the mise `[settings]` and rerun setup.

Initial setup uses Git, mise and system commands. It reads the GitHub repository and default branch from origin and runs `prepare-template` with the verified `chrono-host-bootstrap`. With that tool disabled, setup temporarily installs a copy from the pinned recipe, verifies it and removes it after use.

## Work in this repository

The checkout adopts all upstream rules by default. Use `.chrono-harness/rules.json` to select rule IDs. Read the root instructions and the file registry for the current host. [English working instructions](../CLAUDE.en.md) · [Generated guide](../CLAUDE.md) · [File registry](FILEMAP.json)

Use `mise exec -- chrono-pr pr-status --pr NUMBER --head-sha SHA` to query GitHub for a specific candidate. When this repository has other local PR reminders, PR commands include a single line on stderr. No separate lookup is needed.

The origin supplies the repository. The platform event or remote HEAD determines the target branch. Configure required checks and timeouts in `.chrono-harness/pr-policy.json`.

Open a GitHub issue to use the included roadmap. Issue and milestone workflows follow the current repository default branch. A `version` entry in `.chrono-harness/release.json` groups issues by release.

## Retain local check artifacts

Repositories that store original check results in the runner can enable retention after the first setup and host configuration commit. Run the following command at the repository root, rerun `mise run harness-setup` and commit the generated policy.

```sh
uvx --from copier==9.19.1 copier update --defaults --vcs-ref :current: --answers-file .chrono-harness/template-answers.yml -d local_check_retention=true
```

To expire the last successful full check report too, add `-d 'expire_local_check_slots=[".chrono-harness/state/collection/check.json"]'` to the same command and replace the example with the registered report path. The default list is empty. Move results requiring longer retention to durable storage before expiry.

<a id="rust-verus"></a>

## Rust business proofs

For every Rust business decision, identify the outcomes its caller can observe on success, rejection and boundary inputs. State those outcomes as `ensures` clauses on the production function that makes the decision. For example, the pagination contract requires an empty page and no cursor when the page size is zero. Pass facts obtained from HTTP, the database or external services into the verified decision. Use behavior tests to check how the caller obtains those facts and uses the result.

Bind the production source to its proof root and test plan in `.chrono-harness/FILEMAP.json`. Register the Verus operation with `--no-cheating` and `--no-external-by-default` in `.chrono-harness/projects.json` and schedule it in the production project or script’s test plan. Reuse an existing operation when its proof root covers the function. Run `mise exec -- chrono-harness check` on the committed candidate. Report each changed production function, the business outcome it guarantees, its verification operation and the observed passing result.

The API and deployment test plans invoke the installed `chrono-judge-registration rust-contracts .chrono-harness/config.json` with the `api` and `deploy-spec` unit arguments respectively. Changes to project, plan or file registrations select `validate.rust-contract-inventory` for the complete inventory. When adding a Rust production unit, schedule its scoped contract check in its normal test plan and register the matching test edges for its production source files.

For `missing a production Verus ensures contract`, open the reported file, line and function. Use `#[cfg_attr(verus_keep_ghost, verus_spec(...))]` on the production function or write native `ensures` clauses inside `verus! { ... }`. For `register the production source`, check the links between that function’s source, proof root, Verus operation and test plan.

For a function limited to external calls, protocol conversion or framework forwarding, place `// verus-boundary <sha256> <reason>` beside the declaration. Use the digest from the function’s CI diagnostic and name the external operation or verified decision it calls. For example, the annotation on `Store::threads` describes creation of the discussion indexes through the MongoDB driver. When the function changes, review its business decisions and behavior tests before updating the digest.

List handlers pass ordered rows and a page size to `api/src/pagination.rs`. The registered `verify.pagination` action proves that the function keeps the prefix of that size and returns its last index when the prefix is nonempty and more rows exist. A zero page size yields an empty page and no cursor. Threads and comments use a page size of 20 and read the ID at the returned index. The API behavior tests cover MongoDB ordering and HTTP responses.

Service account grants use the registered `verify.proxy-condition` operation and the production functions in `api/src/permissions/decision.rs`. The proof covers the personal administrator decision, candidate and revision requirements, and an update to one account list entry. It assumes the site has authenticated the NyxID signature, replay check and delegated responses, looked up the same action and subject in its policy, and applied a MongoDB revision check when persisting. The HTTP tests exercise those boundaries.

## Dependency updates

This template checks GitHub Actions, web npm packages (including Assistant SDK tags) and API Cargo dependencies daily against the current default branch. Enable **Allow auto-merge** and require the applicable PR checks for that branch to allow passing Dependabot PRs to merge automatically.

Run `mise run harness-setup` once and commit the repository and branch settings before changing dependency updates. Copier's `dependabot_updates` accepts native v2 update entries with `package-ecosystem`, `directory` or `directories`, and `schedule`. For a weekly schedule, use `schedule.interval: weekly`. Put the full desired list under the top-level key `dependabot_updates` in a YAML data file, then apply it with the following command.

```sh
uvx --from copier==9.19.1 copier update --defaults --vcs-ref :current: --answers-file .chrono-harness/template-answers.yml --data-file updates.yml
```

Set `dependabot_auto_merge: false` for manual merges or `dependabot_updates: []` to disable scheduled updates. Review and commit `.github/dependabot.yml`, `.github/workflows/dependabot-auto-merge.yml` and the answers file together. GitHub's security updates are managed separately in repository settings.
