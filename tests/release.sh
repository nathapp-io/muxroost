#!/usr/bin/env bash
# Exercise publication without GitHub access or credentials.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
export GITHUB_REPOSITORY=example/muxroost GITHUB_SHA=tested GITHUB_REF_NAME=v1.0.0-preview.3
linux=muxroost-Linux-x86_64.tar.gz
mac=muxroost-Darwin-universal.tar.gz

# An immutable release must receive every asset in its single create command.
cat > gh <<'MOCK'
#!/usr/bin/env bash
set -eu
case "$1 $2" in
  "api repos/example/muxroost/commits/refs/tags/$GITHUB_REF_NAME") echo "${HEAD_SHA:-tested}" ;;
  "release create")
    echo create >> ../calls
    [[ "$3" == "$GITHUB_REF_NAME" && "$*" == *--verify-tag* ]]
    if [[ "$3" == *-* ]]; then
      [[ "$*" == *--prerelease* && "$*" == *--latest=false* ]]
    else
      [[ "$*" != *--prerelease* && "$*" != *--latest=false* ]]
    fi
    mkdir ../published
    for file in "$@"; do
      if [[ -f "$file" ]]; then cp "$file" ../published/; fi
    done ;;
  *) exit 2 ;;
esac
MOCK
chmod +x gh
export PATH="$work:$PATH"

package() {
  rm -rf dist
  mkdir dist
  for file in "$@"; do
    echo "$file" > "dist/$file"
    (cd dist && sha256sum "$file" > "$file.sha256")
  done
}
publish() { bash "$root/scripts/publish.sh"; }
reject() {
  if publish >rejected.log 2>&1; then
    echo "Unexpected publication for $GITHUB_REF_NAME" >&2
    exit 1
  fi
  test ! -e calls
}
for GITHUB_REF_NAME in v1.0.0-preview.3 v1.0.0; do
  package "$linux"
  reject
  package "$mac"
  reject
  package "$linux" "$mac" muxroost-Darwin-x86_64.tar.gz
  reject
  # A release for one kind of Mac must never be published by mistake.
  package "$linux" muxroost-Darwin-arm64.tar.gz
  reject
  package "$linux" "$mac"
  HEAD_SHA=moved reject
  echo tampered >> "dist/$linux"
  reject
  package "$linux" "$mac"
  rm "dist/$mac.sha256"
  reject
  package "$linux" "$mac"
  publish
  test "$(cat calls)" = create
  diff -r dist published
  (cd published && sha256sum -c "$linux.sha256" "$mac.sha256")
  mv published "$GITHUB_REF_NAME"
  rm calls
done
echo 'Release tests passed'
