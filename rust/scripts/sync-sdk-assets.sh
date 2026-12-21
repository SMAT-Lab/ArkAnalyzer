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
cd "$(dirname "$0")/.."

# Prefetch the pinned ohos-typescript tarball used by arkanalyzer-core/build.rs.
OHOS_TS_VERSION="4.9.5-r11"
TARBALL="ohos-typescript-${OHOS_TS_VERSION}.tgz"
SHA256="08d9c84ae197a2ace0adf3b0511c87439e7fd1d5106c8742b4a25b8de8e2d3dd"
CACHE_DIR="${CARGO_TARGET_DIR:-target}/ohos-sdk-cache"
DEST="${CACHE_DIR}/${TARBALL}"

mkdir -p "$CACHE_DIR"
if [[ -f "$DEST" ]] && echo "${SHA256}  ${DEST}" | shasum -a 256 -c - >/dev/null 2>&1; then
  echo "sdk tarball cached: $DEST"
  exit 0
fi

tmpdir=$(mktemp -d)
trap 'rm -rf "$tmpdir"' EXIT
(
  cd "$tmpdir"
  npm pack "ohos-typescript@${OHOS_TS_VERSION}" >/dev/null
)
cp "$tmpdir/$TARBALL" "$DEST"
echo "${SHA256}  ${DEST}" | shasum -a 256 -c -
echo "sdk tarball: $DEST"
