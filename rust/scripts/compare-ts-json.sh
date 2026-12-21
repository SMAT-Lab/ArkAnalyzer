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

set -euo pipefail

project="${1:?usage: compare-ts-json.sh <project-dir> [infer]}"
infer="${2:-1}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
node_bin="${NODE_BIN:-node}"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

"$node_bin" "$root/rust/scripts/ts-dump.js" --project "$project" --infer "$infer" --format json --output "$tmp/ts"
cargo run --quiet --manifest-path "$root/rust/Cargo.toml" -p arkanalyzer-cli -- --project "$project" --infer "$infer" --format json --output "$tmp/rs"

git diff --no-index --no-color "$tmp/ts" "$tmp/rs"
