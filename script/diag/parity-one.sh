#!/usr/bin/env bash
set -euo pipefail
if [ $# -lt 1 ]; then
    echo "usage: $0 <resource-name> [infer-times]" >&2
    exit 2
fi
resource="$1"
project_resource="${resource%%/*}"
infer="${2:-1}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
export CARGO_HOME="${CARGO_HOME:-/tmp/arkanalyzer-cargo-home}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/arkanalyzer-workspace-check}"
ts_dir="/tmp/diag_ts_${project_resource}"
rs_dir="/tmp/diag_rs_${project_resource}"
rm -rf "$ts_dir" "$rs_dir"
if [ -x /tmp/node-shim/node ] && [ -f /tmp/ts-dump.js ]; then
    ( cd "$root" && PATH="/tmp/node-shim:$PATH" ELECTRON_RUN_AS_NODE=1 node /tmp/ts-dump.js \
        --project "$root/tests/resources/$project_resource" --infer "$infer" --format text --output "$ts_dir" >/dev/null 2>&1 ) || true
fi
( cd "$root/rust" && cargo run -q -p arkanalyzer-cli -- \
    --project "$root/tests/resources/$project_resource" --infer "$infer" --format text --output "$rs_dir" >/dev/null 2>&1 )
if [ ! -d "$ts_dir" ]; then
    echo "no TypeScript baseline for $resource (run /tmp/ts-dump.js first)" >&2
    exit 1
fi
diff_lines=$(git diff --no-index --no-color "$ts_dir" "$rs_dir" 2>/dev/null | grep -c '^[+-][^+-]' || true)
echo "resource=$resource infer=$infer diff_lines=$diff_lines"
git diff --no-index --no-color "$ts_dir" "$rs_dir" 2>/dev/null | grep -E '^[+-][^+-]' | head -20 || true
