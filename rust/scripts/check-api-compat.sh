#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo test -p arkanalyzer --test public_api
cargo package --workspace
