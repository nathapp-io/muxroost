#!/usr/bin/env bash
set -euo pipefail
tag=${GITHUB_REF_NAME:?}
export GH_REPO=${GITHUB_REPOSITORY:?}
cd dist
shopt -s nullglob
archives=(muxroost-*.tar.gz)
linux=muxroost-Linux-x86_64.tar.gz
mac=muxroost-Darwin-universal.tar.gz
if [[ ${#archives[@]} != 2 || ! -f "$linux" || ! -f "$mac" ]]; then
  echo "::error::Expected one Linux and one universal macOS archive"
  exit 1
fi
files=()
for archive in "${archives[@]}"; do
  sha256sum "$archive" | cmp - "$archive.sha256"
  files+=("$archive" "$archive.sha256")
done

# Resolve the tag explicitly, including annotated tags, even if a branch shares its name.
current=$(gh api "repos/$GH_REPO/commits/refs/tags/$tag" --jq .sha)
if [[ "$current" != "$GITHUB_SHA" ]]; then
  echo "::error::Release tag changed during verification"
  exit 1
fi
create=(release create "$tag" --verify-tag --title "MuxRoost ${tag#v}" --generate-notes)
if [[ "$tag" == *-* ]]; then
  create+=(--prerelease --latest=false)
fi
# gh uploads all four files to a draft before the release becomes immutable.
gh "${create[@]}" "${files[@]}"
