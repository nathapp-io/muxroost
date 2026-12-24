#!/usr/bin/env bash
set -euo pipefail
platform=$1
tag=${GITHUB_REF_NAME:?}
export GH_REPO=${GITHUB_REPOSITORY:?}
cd dist
shopt -s nullglob
archives=(muxroost-*.tar.gz)
linux=muxroost-Linux-x86_64.tar.gz
mac=(muxroost-Darwin-*.tar.gz)
case "$platform" in
  linux) [[ "$tag" == *-* && ${#archives[@]} == 1 && -f "$linux" ]] ;;
  macos) [[ "$tag" == *-* && ${#archives[@]} == 1 && ${#mac[@]} == 1 ]] ;;
  both)  [[ "$tag" != *-* && ${#archives[@]} == 2 && -f "$linux" && ${#mac[@]} == 1 ]] ;;
  *) false ;;
esac || {
  echo "::error::Unexpected archives or tag for $platform"
  exit 1
}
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
if [[ "$platform" == both ]]; then
  gh "${create[@]}" "${files[@]}"
elif metadata=$(gh release view "$tag" --json isPrerelease,isDraft,assets --jq '.isPrerelease, .isDraft, .assets[].name'); then
  mapfile -t fields <<< "$metadata"
  [[ ${fields[0]} == true && ${fields[1]} == false ]] || {
    echo "::error::Expected a published prerelease"
    exit 1
  }
  archive=${archives[0]}
  # A rebuilt archive may have different timestamps. Never mix it with an old checksum.
  if grep -Fxq "$archive" <<< "$metadata"; then
    if grep -Fxq "$archive.sha256" <<< "$metadata"; then
      echo "$archive already published"
      exit 0
    fi
    gh release download "$tag" --pattern "$archive" --dir existing
    (cd existing && sha256sum "$archive" > "$archive.sha256")
    gh release upload "$tag" "existing/$archive.sha256"
  elif grep -Fxq "$archive.sha256" <<< "$metadata"; then
    gh release download "$tag" --pattern "$archive.sha256" --dir existing
    cmp "$archive.sha256" "existing/$archive.sha256"
    gh release upload "$tag" "$archive"
  else
    gh release upload "$tag" "${files[@]}"
  fi
else
  gh "${create[@]}" --prerelease --latest=false "${files[@]}"
fi
