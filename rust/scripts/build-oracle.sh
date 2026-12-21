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

# Build a reproducible TypeScript oracle from a pinned mainline commit.
#
# The oracle is the TS side of every IR parity check (roadmap §3.2 C1, decision D7):
# it must come from a pinned `arkanalyzer-master` commit, never from a checked-in
# build artifact. `rust/oracle.lock.json` records the commit and the hash of the emitted
# tree so a drifting toolchain shows up as a hash mismatch instead of a silent diff.
set -euo pipefail

script_dir="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$script_dir/../.." && pwd)"
lock="$root/rust/oracle.lock.json"
cache_parent="$root/rust/target/oracle"

usage() {
    cat <<'EOF'
usage: build-oracle.sh [options]

  --commit <rev>    mainline revision to build (default: rust/oracle.lock.json, else master)
  --repo <path>     mainline checkout (default: $ARKANALYZER_MAINLINE, then ../arkanalyzer-master, then this repo)
  --out <dir>       cache directory (default: rust/target/oracle/<short-sha>)
  --print-root      ensure the oracle is built and print its root (contains lib/)
  --print-resources print the corpus directory names of the pinned commit
  --check           build if needed, then compare against rust/oracle.lock.json
  --write-lock      rewrite rust/oracle.lock.json from the current build
  --force           rebuild even when the cache is warm
  --quiet           only print warnings and errors

Environment:
  ARKANALYZER_MAINLINE       mainline checkout (same as --repo)
  ARKANALYZER_ORACLE_COMMIT  revision to build (same as --commit)
  ARKANALYZER_ORACLE_CACHE   cache root instead of rust/target/oracle
EOF
}

commit_arg=""
repo_arg=""
out_arg=""
mode="root"
force=0
quiet=0

while [ $# -gt 0 ]; do
    case "$1" in
        --commit) commit_arg="${2:?--commit needs a value}"; shift 2 ;;
        --repo) repo_arg="${2:?--repo needs a value}"; shift 2 ;;
        --out) out_arg="${2:?--out needs a value}"; shift 2 ;;
        --print-root) mode="root"; shift ;;
        --print-resources) mode="resources"; shift ;;
        --check) mode="check"; shift ;;
        --write-lock) mode="write-lock"; shift ;;
        --force) force=1; shift ;;
        --quiet) quiet=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "unknown argument: $1" >&2; usage >&2; exit 2 ;;
    esac
done

log() {
    if [ "$quiet" -eq 0 ]; then
        echo "$@" >&2
    fi
}

die() {
    echo "build-oracle: $*" >&2
    exit 1
}

hash_stream() {
    if command -v shasum >/dev/null 2>&1; then
        shasum -a 256
    else
        sha256sum
    fi
}

hash_files_stdin() {
    # files arrive NUL-separated on stdin, already in a deterministic order
    if command -v shasum >/dev/null 2>&1; then
        xargs -0 shasum -a 256
    else
        xargs -0 sha256sum
    fi
}

lock_field() {
    # lock_field <key>: read a top-level string field from oracle.lock.json
    [ -f "$lock" ] || return 0
    sed -n "s/.*\"$1\"[[:space:]]*:[[:space:]]*\"\{0,1\}\([^\",}]*\)\"\{0,1\}.*/\1/p" "$lock" | head -1
}

resolve_repo() {
    if [ -n "$repo_arg" ]; then
        printf '%s\n' "$repo_arg"
        return
    fi
    if [ -n "${ARKANALYZER_MAINLINE:-}" ]; then
        printf '%s\n' "$ARKANALYZER_MAINLINE"
        return
    fi
    if [ -d "$root/../arkanalyzer-master/.git" ] || [ -f "$root/../arkanalyzer-master/.git" ]; then
        printf '%s\n' "$root/../arkanalyzer-master"
        return
    fi
    printf '%s\n' "$root"
}

repo="$(resolve_repo)"
[ -d "$repo" ] || die "mainline checkout not found: $repo"
git -C "$repo" rev-parse --git-dir >/dev/null 2>&1 || die "not a git checkout: $repo"

commit="${commit_arg:-${ARKANALYZER_ORACLE_COMMIT:-$(lock_field commit)}}"
commit="${commit:-master}"

sha="$(git -C "$repo" rev-parse --verify --quiet "$commit^{commit}")" ||
    die "revision '$commit' is not in $repo (fetch the mainline first, or pass --commit)"

short="$(printf '%s' "$sha" | cut -c1-12)"
cache_root="${out_arg:-${ARKANALYZER_ORACLE_CACHE:-$cache_parent}}"
out="$cache_root/$short"
marker="$out/oracle.json"

node_modules="$root/node_modules"
[ -d "$node_modules" ] || die "missing $node_modules (run npm install in $root first)"

run_tsc() {
    if [ -x "$node_modules/.bin/tsc" ]; then
        "$node_modules/.bin/tsc" "$@"
    else
        npx tsc "$@"
    fi
}

tsc_version="$(run_tsc --version 2>/dev/null | sed -n 's/^Version \([0-9][0-9.]*\)$/\1/p')"
tsc_version="${tsc_version:-unknown}"

marker_field() {
    [ -f "$marker" ] || return 0
    sed -n "s/.*\"$1\"[[:space:]]*:[[:space:]]*\"\{0,1\}\([^\",}]*\)\"\{0,1\}.*/\1/p" "$marker" | head -1
}

cached() {
    [ -f "$marker" ] && [ -f "$out/lib/index.js" ] || return 1
    [ "$(marker_field commit)" = "$sha" ] || return 1
    [ "$(marker_field tscVersion)" = "$tsc_version" ] || return 1
}

build() {
    log "building oracle $sha from $repo"
    local staging
    staging="$out.tmp.$$"
    rm -rf "$staging"
    mkdir -p "$staging"
    git -C "$repo" archive "$sha" | tar -x -C "$staging"
    [ -f "$staging/tsconfig.prod.json" ] || die "no tsconfig.prod.json in $repo@$short"
    ln -sfn "$node_modules" "$staging/node_modules"
    (
        cd "$staging"
        run_tsc -p tsconfig.prod.json --outDir lib >/dev/null
    ) || die "tsc failed for $repo@$short (rerun with --force and inspect the output)"
    [ -f "$staging/lib/index.js" ] || die "tsc produced no lib/index.js for $repo@$short"

    local files tree_sha
    files="$(find "$staging/lib" -type f \( -name '*.js' -o -name '*.d.ts' \) | wc -l | tr -d ' ')"
    tree_sha="$(
        cd "$staging/lib" &&
            find . -type f \( -name '*.js' -o -name '*.d.ts' \) -print0 |
            LC_ALL=C sort -z |
            hash_files_stdin |
            hash_stream |
            cut -d' ' -f1
    )"
    cat >"$staging/oracle.json" <<EOF
{
  "commit": "$sha",
  "commitShort": "$short",
  "repoHint": "$(basename "$repo")",
  "tscVersion": "$tsc_version",
  "files": $files,
  "treeSha256": "$tree_sha"
}
EOF
    rm -rf "$out"
    mv "$staging" "$out"
    log "oracle ready: $out ($files files, tree $tree_sha)"
}

ensure_built() {
    if [ "$force" -eq 1 ]; then
        build
    elif cached; then
        log "oracle cached: $out"
    else
        build
    fi
}

write_lock() {
    ensure_built
    cp "$marker" "$lock"
    log "wrote $lock"
}

check_lock() {
    [ -f "$lock" ] || die "missing $lock (run --write-lock once and commit the result)"
    ensure_built
    local want_commit want_tsc want_sha got_commit got_tsc got_sha
    want_commit="$(lock_field commit)"
    want_tsc="$(lock_field tscVersion)"
    want_sha="$(lock_field treeSha256)"
    got_commit="$(marker_field commit)"
    got_tsc="$(marker_field tscVersion)"
    got_sha="$(marker_field treeSha256)"
    if [ "$want_commit" != "$got_commit" ]; then
        die "oracle commit drifted: lock=$want_commit build=$got_commit"
    fi
    if [ "$want_tsc" != "$got_tsc" ]; then
        echo "oracle tsc drifted: lock=$want_tsc build=$got_tsc" >&2
        exit 1
    fi
    if [ "$want_sha" != "$got_sha" ]; then
        echo "oracle tree drifted: lock=$want_sha build=$got_sha" >&2
        exit 1
    fi
    echo "oracle matches lock: ${want_commit} (tsc $want_tsc, $want_sha)"
}

case "$mode" in
    root)
        ensure_built
        printf '%s\n' "$out"
        ;;
    resources)
        git -C "$repo" ls-tree -d --name-only "$sha:tests/resources" | LC_ALL=C sort
        ;;
    check) check_lock ;;
    write-lock) write_lock ;;
esac
