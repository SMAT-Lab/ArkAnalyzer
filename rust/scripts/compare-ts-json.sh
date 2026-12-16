#!/usr/bin/env bash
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
