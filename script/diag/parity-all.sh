#!/usr/bin/env bash
#
# Copyright (c) 2026 Huawei Device Co., Ltd.
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

set -uo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
workdir="${PARITY_WORKDIR:-/tmp/arkanalyzer-parity}"
export CARGO_HOME="${CARGO_HOME:-/tmp/arkanalyzer-cargo-home}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/arkanalyzer-workspace-check}"
node_bin="${PARITY_NODE:-/tmp/node-shim/node}"
ts_dump="${PARITY_TS_DUMP:-/tmp/ts-dump.js}"
skip="${PARITY_SKIP:-perf callgraph pta ifds reachingDef scc viewtree checker}"
mkdir -p "$workdir"
pass=0
total=0
diffs=""
for dir in tests/resources/*/; do
    name="$(basename "$dir")"
    case " $skip " in *" $name "*) continue;; esac
    total=$((total + 1))
    ts_dir="$workdir/ts_$name"
    rs_dir="$workdir/rs_$name"
    rm -rf "$ts_dir" "$rs_dir"
    if [ -x "$node_bin" ] && [ -f "$ts_dump" ]; then
        PATH="$(dirname "$node_bin"):$PATH" ELECTRON_RUN_AS_NODE=1 "$node_bin" "$ts_dump" \
            --project "$root/$dir" --infer 1 --format text --output "$ts_dir" >/dev/null 2>&1 || { diffs="$diffs F:$name"; continue; }
    else
        echo "missing TypeScript harness ($node_bin / $ts_dump)" >&2
        exit 2
    fi
    ( cd "$root/rust" && cargo run -q -p arkanalyzer-cli -- --project "$root/$dir" --infer 1 --format text --output "$rs_dir" ) >/dev/null 2>&1 || { diffs="$diffs F:$name"; continue; }
    if git diff --no-index --quiet --no-color "$ts_dir" "$rs_dir" >/dev/null 2>&1; then
        pass=$((pass + 1))
    else
        lines=$(git diff --no-index --no-color "$ts_dir" "$rs_dir" 2>/dev/null | grep -c '^[+-][^+-]')
        diffs="$diffs D:$name($lines)"
    fi
done
echo "text_pass=$pass/$total"
echo "diffs=$diffs"
