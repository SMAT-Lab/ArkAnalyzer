#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
count=$(find crates/arkanalyzer-core/assets/sdk -name 'lib.es*.d.ts' | wc -l | tr -d ' ')
test "$count" = "45"
echo "sdk assets: $count"
