#!/bin/bash
#
# Copyright (c) 2024-2026 Huawei Device Co., Ltd.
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
#
# Mirror release branches and all tags from GitCode to GitHub:
#   master           -> GitHub master
#   arkanalyzer-1.x  -> GitHub arkanalyzer-1.x
#   refs/tags/*      -> GitHub refs/tags/*  (GitCode wins on conflict)
# Create the GitHub repository first; override GITHUB_REPO via argument or edit DEFAULT_GITHUB_REPO.
#
# Usage: ./script/mirror-to-github.sh [github_repo_url]
# Example: ./script/mirror-to-github.sh
# Example: ./script/mirror-to-github.sh git@github.com:SMAT-Lab/ArkAnalyzer.git
#

set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(dirname "$SCRIPT_DIR")"
DEFAULT_GITHUB_REPO="git@github.com:SMAT-Lab/ArkAnalyzer.git"
GITHUB_REPO="${1:-$DEFAULT_GITHUB_REPO}"
# Same-name mapping: origin branch -> GitHub branch of the same name
BRANCHES=(master arkanalyzer-1.x rust-poc)

cd "$REPO_DIR"

# Ensure remote "github" exists and points at GITHUB_REPO
if git remote | grep -q '^github$'; then
  git remote set-url github "$GITHUB_REPO"
else
  git remote add github "$GITHUB_REPO"
fi

# Origin: branches + tags (force so local tags match GitCode when they diverge)
git fetch origin --tags --force
# GitHub: branches only (needed for --force-with-lease). Do NOT fetch tags —
# divergent same-name tags would reject the fetch and abort under set -e.
git fetch github

for branch in "${BRANCHES[@]}"; do
  if git show-ref --verify --quiet "refs/remotes/origin/${branch}"; then
    src="refs/remotes/origin/${branch}"
  elif git show-ref --verify --quiet "refs/heads/${branch}"; then
    src="refs/heads/${branch}"
  else
    echo "Skip ${branch}: not found on origin or locally"
    continue
  fi
  dst="refs/heads/${branch}"

  echo "Mirroring ${src} to GitHub ${branch} with force-with-lease..."
  # Full refnames required when src is a remote-tracking ref (otherwise git
  # sees a commit object and cannot guess refs/heads/ on the remote).
  git push --force-with-lease github "${src}:${dst}"
done

# Mirror all tags; --force so GitCode tip wins when a tag already exists on GitHub
echo "Mirroring all tags from origin to GitHub..."
git push github 'refs/tags/*:refs/tags/*' --force

echo "Done. GitHub branches updated: ${BRANCHES[*]}; all tags mirrored."
