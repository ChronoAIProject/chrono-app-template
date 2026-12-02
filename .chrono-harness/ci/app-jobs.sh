#!/usr/bin/env bash
set -euo pipefail

# Query the current judge with both fixed Git revisions and their registered inputs.
export PATH="$PWD/.chrono-harness/bin:$PATH"
jq -n --arg base "$1" --arg candidate "$2" \
  '{config: ".chrono-harness/config.json", base: $base, candidate: $candidate, scheduling: true}' |
  chrono-judge-filemap endpoint-tests |
  jq -ce '
    [.findings[] | select(.level == "error")] as $errors |
    if ($errors | length) > 0 then error($errors | tojson) else .reached end |
    if type != "array" then error("missing reached FILEMAP nodes") else . end |
    {web: (index("file:.github/workflows/web.yml") != null),
     api: (index("file:.github/workflows/api.yml") != null),
     spec: (index("file:.github/workflows/deploy-check.yml") != null)}
  '
