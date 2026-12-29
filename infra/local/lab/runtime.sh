#!/bin/sh
# Cargo's checkout remote points at its local cache. Match the declared Git
# source against Cargo's resolved direct dependency and the checkout itself.
# https://doc.rust-lang.org/1.97.0/cargo/commands/cargo-metadata.html#output-format
runtime_manifest() (
    metadata=$(rustup run --install 1.97.0 cargo metadata --locked --format-version 1 \
        --manifest-path api/Cargo.toml) || return
    record=$(printf '%s\n' "$metadata" | jq -er '
        .resolve.root as $api
        | (.packages[] | select(.id == $api) | .dependencies[]
            | select(.name == "chrono-app-runtime").source) as $declared
        | (.resolve.nodes[] | select(.id == $api).dependencies) as $direct
        | .packages[] | select(.name == "chrono-app-runtime")
        | select(.id as $id | $direct | index($id))
        | $declared, .source, .version, .manifest_path') || {
        rc=$?
        printf 'Cannot resolve the API dependency chrono-app-runtime.\n' >&2
        return "$rc"
    }
    # One direct match, with paths kept intact even under a spaced CARGO_HOME.
    {
        IFS= read -r declared && IFS= read -r resolved &&
        IFS= read -r version && IFS= read -r manifest &&
        ! IFS= read -r _
    } <<EOF || { printf 'Missing or ambiguous chrono-app-runtime dependency.\n' >&2; return 2; }
$record
EOF
    case "$manifest" in /*/Cargo.toml) ;; *) printf 'Invalid runtime manifest path.\n' >&2; return 2 ;; esac
    directory=${manifest%/*}
    oid=$(git -C "$directory" rev-parse --verify HEAD) || return
    case "$oid" in *[!0-9a-f]*) printf 'Invalid runtime revision.\n' >&2; return 2 ;; esac
    if [ "${#oid}" -ne 40 ] ||
       [ "$declared" != "git+https://github.com/ChronoAIProject/chrono-app-runtime?rev=$oid" ] ||
       [ "$resolved" != "$declared#$oid" ]; then
        printf 'Expected the official runtime pinned to checkout %s in the API manifest and lock.\n' "$oid" >&2
        return 2
    fi
    git -C "$directory" diff --quiet HEAD -- || {
        rc=$?
        printf 'Cannot verify clean runtime sources at %s.\n' "$oid" >&2
        return "$rc"
    }
    # Resolve the exact public tag in the API job. The publisher records the
    # verified main push in its release body. Neither lookup uses "latest".
    if [ "${1:-}" = --release ]; then
        published=$(gh api graphql -f query='query($tag:String!) {
          repository(owner:"ChronoAIProject", name:"chrono-app-runtime") {
            release(tagName:$tag) { tagName isDraft isPrerelease tag { target { oid } } description }
          }
        }' -f tag="v$version" --jq '
          .data.repository.release |
          [.tagName,.isDraft,.isPrerelease,.tag.target.oid,.description] | map(tostring) | join(":")') || return
        prefix="v$version:false:false:$oid:Verified main push $oid. https://github.com/ChronoAIProject/chrono-app-runtime/actions/runs/"
        case "$published" in
            "$prefix"*/attempts/*) ;;
            *) printf 'Expected a stable runtime release v%s verified at %s.\n' "$version" "$oid" >&2; return 2 ;;
        esac
        receipt=${published#"$prefix"}
        for number in "${receipt%%/attempts/*}" "${receipt#*/attempts/}"; do
            case "$number" in
                ''|0*|*[!0-9]*) printf 'Invalid runtime check run or attempt.\n' >&2; return 2 ;;
            esac
        done
    fi
    printf 'chrono-app-runtime %s %s\n' "$version" "$oid" >&2
    printf '%s\n' "$manifest"
)

api_test() {
    rustup run --install 1.97.0 cargo test --locked --manifest-path api/Cargo.toml \
        --target-dir .chrono-harness/state/api/cargo "$@"
}

# The lab has only one Redis primary. The extra brokers belong to CI.
runtime_test() (
    unset TEST_REDIS_NO_AOF_URL TEST_REDIS_DENIED_URL
    manifest=$1
    shift
    rustup run --install 1.97.0 cargo test --locked --manifest-path "$manifest" \
        --target-dir .chrono-harness/state/lab-load/cargo \
        --features commands,workflow,summer --example summer_jobs "$@"
)

contract_test() {
    if [ "$2" = application_job_recovery ]; then
        runtime_test "$1" -- --ignored --exact "$2" --show-output
    else
        api_test "$2" -- --ignored --exact --test-threads=1 --show-output
    fi
}

# A filter matching nothing exits zero. With --show-output, libtest prints
# captured output first, then a final successes: list just before each summary.
# Only that list identifies the test. Other API binaries may have no matches.
contract_result() (
    [ "$1" -eq 0 ] || return "$1"
    list=none passed=0
    while IFS= read -r line; do
        case "$line" in
            '') continue ;;
            'successes:') list=empty ;;
            "    $2")
                if [ "$list" = empty ]; then list=match; else list=none; fi ;;
            'test result: ok. 1 passed; 0 failed; 0 ignored;'*)
                [ "$list" = match ] && [ "$passed" = 0 ] || return 1
                printf '    %s\n%s\n' "$2" "$line"
                passed=1 list=none ;;
            'test result: ok. 0 passed; 0 failed; 0 ignored;'*)
                [ "$list" != match ] || return 1
                list=none ;;
            'test result:'*) return 1 ;;
            '15001 fresh '*) printf '%s\n' "$line"; list=none ;;
            *) list=none ;;
        esac
    done
    [ "$passed" -eq 1 ]
)
