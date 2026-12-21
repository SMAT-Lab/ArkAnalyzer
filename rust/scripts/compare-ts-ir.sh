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

# Diff the text IR of one project between the pinned TypeScript oracle and the Rust CLI.
#
# The TS side always comes from the oracle built by `build-oracle.sh` (roadmap §3.2 C1 /
# decision D7): the checked-in `lib/` is not reproducible from source and must not be used.
set -euo pipefail

project="${1:?usage: compare-ts-ir.sh <project-dir> [infer]}"
infer="${2:-1}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
node_bin="${NODE_BIN:-node}"

oracle_root="${ARKANALYZER_ORACLE:-}"
if [ -z "$oracle_root" ]; then
    oracle_root="$("$root/rust/scripts/build-oracle.sh" --print-root --quiet)"
fi
if [ ! -f "$oracle_root/lib/index.js" ]; then
    echo "compare-ts-ir: $oracle_root has no lib/index.js (build the oracle first)" >&2
    exit 2
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

ARKANALYZER_ROOT="$oracle_root" "$node_bin" "$root/rust/scripts/ts-dump.js" \
    --project "$project" --infer "$infer" --format text --output "$tmp/ts"
cargo run --quiet --manifest-path "$root/rust/Cargo.toml" -p arkanalyzer-cli -- \
    --project "$project" --infer "$infer" --format text --output "$tmp/rs"

git diff --no-index --no-color "$tmp/ts" "$tmp/rs"
