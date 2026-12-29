#!/bin/sh
set -eu
. infra/local/lab/images.sh
actual=1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef
check_digest "sha256:$actual"
for invalid in "" "sha256:" "$actual" "sha256:${actual}0" "sha256:${actual%?}" "sha256:z${actual%?}"; do
    if check_digest "$invalid"; then exit 1; fi
done
git() {
    case "$*" in
        "diff --quiet old new -- .dockerignore api/Dockerfile api/Cargo.toml api/Cargo.lock api/src app.config.json locales.json web docs/architecture.md docs/architecture.zh.md docs/quickstart.md docs/quickstart.zh.md docs/identity.md docs/identity.zh.md docs/deployment.md docs/deployment.zh.md")
            return "$status" ;;
        *) return 99 ;;
    esac
}
for status in 0 1 128; do
    code=0
    same_sources old new || code=$?
    [ "$code" = "$status" ]
done
printf 'Image input checks passed.\n'
. infra/local/lab/node.sh
DOCKER_HOST=unix://$HOME/.colima/chrono-app-lab/docker.sock
node=k3d-chrono-app-lab-agent-0
label=chrono-app-lab
restarted=no
kubectl() {
    case "$*" in
        "get node $node -o jsonpath={.metadata.labels.lab-role}") printf worker ;;
        "wait --for=condition=Ready node/$node --timeout=90s") return 0 ;;
        *) return 99 ;;
    esac
}
docker() {
    case "$*" in
        "inspect -f {{.Id}} {{.State.Running}} {{index .Config.Labels \"k3d.cluster\"}} {{index .Config.Labels \"k3d.role\"}} $node")
            printf '%s true %s agent' "$actual" "$label" ;;
        "inspect -f {{.State.StartedAt}} $actual") printf '%s' "$restarted" ;;
        "restart --timeout 10 $actual") restarted=yes; return "$status" ;;
        *) return 99 ;;
    esac
}
if restart_worker k3d-chrono-app-lab-server-0; then exit 1; fi
label=other
if restart_worker "$node"; then exit 1; fi
[ "$restarted" = no ]
label=chrono-app-lab
status=124
code=0
restart_worker "$node" >/dev/null || code=$?
[ "$code" = 124 ]
restarted=no
status=0
restart_worker "$node" >/dev/null
[ "$restarted" = yes ]
printf 'Worker ownership checks passed.\n'

# Never contact a real cluster. Exercise the same preflight as the lab.
. infra/local/lab/context.sh
common=/mock/git
LAB_STATE=$common/chrono-app/reliability
KUBECONFIG=$LAB_STATE/kubeconfig
cat() {
    case "$1" in
        "$LAB_STATE/owner") printf '%s' "$owner" ;;
        "$LAB_STATE/uid") printf '%s' "$expected_uid" ;;
        *) exit 99 ;;
    esac
}
kubectl() {
    case "$*" in
        'config current-context') printf '%s' "$context" ;;
        'config view --minify -o jsonpath={.clusters[0].cluster.server}') printf '%s' "$endpoint" ;;
        'config view --minify -o jsonpath={.contexts[0].context.namespace}') printf '%s' "$namespace" ;;
        'get ns chrono-app-lab -o jsonpath={.metadata.uid}:{.metadata.labels.lab}') printf '%s' "$observed" ;;
        *) exit 99 ;;
    esac
}
clients() { return "$client_rc"; }
owner=$common
expected_uid=isolated
observed=isolated:chrono-app
context=k3d-chrono-app-lab
namespace=chrono-app-lab
endpoint=https://127.0.0.1:26443
client_rc=0
require_cluster
for problem in owner socket kubeconfig digest context endpoint label uid empty namespace; do
    rc=0
    (
        case "$problem" in
            owner) owner=/other ;;
            socket) DOCKER_HOST=unix:///other ;;
            kubeconfig) KUBECONFIG=/other ;;
            digest) client_rc=1 ;;
            context) context=other ;;
            endpoint) endpoint=https://example.invalid ;;
            label) observed=isolated:other ;;
            uid) observed=replaced:chrono-app ;;
            empty) expected_uid=; observed=:chrono-app ;;
            namespace) namespace=default ;;
        esac
        require_cluster
    ) 2>/dev/null || rc=$?
    [ "$rc" = 2 ] || { echo "Preflight missed $problem" >&2; exit 1; }
done
printf 'Lab target checks passed.\n'

# The API can keep Ready=True across a VM stop. Require two new heartbeats
# per node. Unrelated events, stale lease deletion and EOF cannot satisfy it.
kubectl() {
    [ "$*" = 'get leases -n kube-node-lease --watch-only --output-watch-events --request-timeout=180s -o jsonpath={.type} {.object.metadata.name}{"\n"}' ] || return 99
    for round in 1 2; do
        for id in server-0 agent-0 agent-1 agent-2; do
            if [ "$id" = agent-2 ] && [ "$round" = 2 ] && [ "$scenario" = stale ]; then
                printf 'DELETED k3d-chrono-app-lab-agent-2\nMODIFIED other\n'
            else
                printf 'MODIFIED k3d-chrono-app-lab-%s\n' "$id"
            fi
        done
    done
}
docker() {
    case "$*" in
        "inspect -f {{.State.Status}} {{.State.StartedAt}} k3d-chrono-app-lab-"*)
            if [ "$scenario" = restart ] && [ "$4" = k3d-chrono-app-lab-agent-2 ]; then
                printf 'restarting old'
            else
                printf 'running boot'
            fi ;;
        *) return 99 ;;
    esac
}
for scenario in stale restart; do
    if wait_for_heartbeats; then echo "Accepted $scenario" >&2; exit 1; fi
done
scenario=live
wait_for_heartbeats
printf 'Fresh node heartbeat checks passed.\n'

# Keep the resolver offline. Simulate both the API declaration and the package
# actually resolved by Cargo, including a checkout path with a space.
. infra/local/lab/runtime.sh
revision=0123456789abcdef0123456789abcdef01234567
official="git+https://github.com/ChronoAIProject/chrono-app-runtime?rev=$revision"
checkout='/mock/Cargo home/checkout'
rustup() {
    [ "$*" = 'run --install 1.97.0 cargo metadata --locked --format-version 1 --manifest-path api/Cargo.toml' ] || return 99
    printf 'resolved graph\n'
    return "$cargo_status"
}
jq() {
    [ "$#" = 2 ] && [ "$1" = -er ] && [ -n "$2" ] || return 99
    IFS= read -r graph && [ "$graph" = 'resolved graph' ] || return 99
    printf '%s\n' "$declaration" "$package" "0.1.2" "$checkout/Cargo.toml"
    if [ "$fault" = duplicate ]; then printf 'another dependency\n'; fi
    return "$parse_status"
}
git() {
    case "$*" in
        "-C $checkout rev-parse --verify HEAD") printf '%s\n' "$head"; return "$git_status" ;;
        "-C $checkout diff --quiet HEAD --") return "$diff_status" ;;
        *) return 99 ;;
    esac
}
for fault in valid foreign floating short nonhex drift duplicate wrong-head changed missing invalid timeout; do
    declaration=$official package=$official#$revision head=$revision
    cargo_status=0 parse_status=0 git_status=0 diff_status=0 expected=2
    case "$fault" in
        valid) expected=0 ;;
        foreign) declaration="git+https://example.invalid/other?rev=$revision"; package=$declaration#$revision ;;
        floating) declaration="git+https://github.com/ChronoAIProject/chrono-app-runtime?branch=dev"; package=$declaration#$revision ;;
        short|nonhex)
            if [ "$fault" = short ]; then head=0123456; else head=z${revision#?}; fi
            declaration="${official%=*}=$head"; package=$declaration#$head ;;
        drift) package=$official#aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa ;;
        duplicate) ;;
        wrong-head) head=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa ;;
        changed) diff_status=1; expected=1 ;;
        missing) git_status=128; expected=128 ;;
        invalid) parse_status=4; expected=4 ;;
        timeout) cargo_status=124; expected=124 ;;
    esac
    rc=0
    manifest=$(runtime_manifest 2>/dev/null) || rc=$?
    [ "$rc" = "$expected" ] || { printf '%s: expected %s, got %s\n' "$fault" "$expected" "$rc" >&2; exit 1; }
    if [ "$rc" = 0 ]; then [ "$manifest" = "$checkout/Cargo.toml" ]; else [ -z "$manifest" ]; fi
done
printf 'Locked runtime source checks passed.\n'

# The API job also checks the published version. The local lab needs no GitHub access.
gh() {
    [ "$1 $2 $3" = 'api graphql -f' ] && [ "$5 $6 $7" = '-f tag=v0.1.2 --jq' ] &&
        [ "$#" = 8 ] || return 99
    case "$4" in
        *'repository(owner:"ChronoAIProject", name:"chrono-app-runtime")'*"release(tagName:\$tag)"*) ;;
        *) return 99 ;;
    esac
    printf '%s\n' "$mock_release"
    return "$github_status"
}
declaration=$official package=$official#$revision head=$revision
cargo_status=0 parse_status=0 git_status=0 diff_status=0
for fault in valid absent preview draft wrong-version moved changed-commit bad-run bad-attempt zero extra timeout; do
    tag=v0.1.2 draft=false preview=false actual=$revision checked=$revision github_status=0 expected=2
    source=42/attempts/1
    case "$fault" in
        valid) expected=0 ;;
        absent) actual= ;;
        preview) preview=true ;;
        draft) draft=true ;;
        wrong-version) tag=v0.1.1 ;;
        moved) actual=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa ;;
        changed-commit) checked=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb ;;
        bad-run) source=42draft/attempts/1 ;;
        bad-attempt) source=42/attempts/1draft ;;
        zero) source=42/attempts/0 ;;
        extra) source=42/attempts/1/attempts/2 ;;
        timeout) github_status=124; expected=124 ;;
    esac
    mock_release="$tag:$draft:$preview:$actual:Verified main push $checked. https://github.com/ChronoAIProject/chrono-app-runtime/actions/runs/$source"
    rc=0
    manifest=$(runtime_manifest --release 2>/dev/null) || rc=$?
    [ "$rc" = "$expected" ] || { printf 'release %s: expected %s, got %s\n' "$fault" "$expected" "$rc" >&2; exit 1; }
    if [ "$rc" = 0 ]; then [ "$manifest" = "$checkout/Cargo.toml" ]; else [ -z "$manifest" ]; fi
done
printf 'Published runtime source checks passed.\n'

TEST_REDIS_NO_AOF_URL=foreign TEST_REDIS_DENIED_URL=foreign
rustup() {
    [ -z "${TEST_REDIS_NO_AOF_URL+x}${TEST_REDIS_DENIED_URL+x}" ] || return 98
    [ "$7" = --manifest-path ] && [ "$8" = "$checkout/Cargo.toml" ] || return 99
    [ "$*" = "run --install 1.97.0 cargo test --locked --manifest-path $checkout/Cargo.toml --target-dir .chrono-harness/state/lab-load/cargo --features commands,workflow,summer --example summer_jobs $arguments" ] || return 99
    printf 'test output\n'
    return "$cargo_status"
}
arguments=--no-run cargo_status=0
[ "$(runtime_test "$checkout/Cargo.toml" --no-run)" = 'test output' ]
arguments='-- --ignored --exact application_job_recovery --show-output'
for cargo_status in 0 101 124; do
    rc=0
    output=$(contract_test "$checkout/Cargo.toml" application_job_recovery) || rc=$?
    [ "$rc" = "$cargo_status" ] && [ "$output" = 'test output' ] || exit 1
done
printf 'Isolated shipping test command checks passed.\n'

rustup() {
    [ "$*" = "run --install 1.97.0 cargo test --locked --manifest-path api/Cargo.toml --target-dir .chrono-harness/state/api/cargo $arguments" ] || return 99
    printf 'API output\n'
    return "$cargo_status"
}
arguments=--no-run cargo_status=0
[ "$(api_test --no-run)" = 'API output' ]
for name in replay::tests::mongo_replicas_claim_live_assertions_and_reject_every_replay \
    replay::tests::redis_replicas_claim_live_assertions_and_reject_every_replay \
    auth::tests::redis_proxy_validates_signature_claims_and_single_use \
    auth::tests::summer_shares_the_configured_clients_without_changing_the_claim_provider; do
    arguments="$name -- --ignored --exact --test-threads=1 --show-output"
    for cargo_status in 0 101; do
        rc=0
        output=$(contract_test "$checkout/Cargo.toml" "$name") || rc=$?
        [ "$rc" = "$cargo_status" ] && [ "$output" = 'API output' ] || exit 1
    done
done
printf 'Isolated API test command checks passed.\n'

name=application_job_recovery
one='test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out'
zero='test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out'
for fault in pass printed stdout split repeated-name empty wrong ignored duplicate nonzero timeout; do
    named="    $name" result=$one extra=$zero cargo_status=0 expected=1 output=
    case "$fault" in
        pass) expected=0 ;;
        printed) output="---- $name stdout ----
    $name"; expected=0 ;;
        stdout) output="---- other stdout ----
    $name"; named="    other" ;;
        split) output="    $name
$zero
running 1 test"; named="    other" ;;
        repeated-name) named="    $name
    $name" ;;
        empty) named=; result=$zero ;;
        wrong) named="    ${name}_other" ;;
        ignored) result='test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 5 filtered out' ;;
        duplicate) extra=$one ;;
        nonzero) cargo_status=101; expected=101 ;;
        timeout) cargo_status=124; expected=124 ;;
    esac
    rc=0
    contract_result "$cargo_status" "$name" >/dev/null <<EOF || rc=$?
running 0 tests
$zero
running 1 test
successes:

$output

successes:
$named

$result
$extra
EOF
    [ "$rc" = "$expected" ] || { printf '%s: expected %s, got %s\n' "$fault" "$expected" "$rc" >&2; exit 1; }
done
printf 'Exact contract result checks passed.\n'
