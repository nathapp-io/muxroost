#!/usr/bin/env bash
# Exercise publication without GitHub access or credentials.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
export GITHUB_REPOSITORY=example/muxroost GITHUB_SHA=tested GITHUB_REF_NAME=v1.0.0-preview.2
linux=muxroost-Linux-x86_64.tar.gz
mac=muxroost-Darwin-arm64.tar.gz

# Model GitHub's refusal to overwrite assets, including across manual retries.
cat > gh <<'MOCK'
#!/usr/bin/env bash
set -eu
case "$1 $2" in
  "api repos/example/muxroost/commits/refs/tags/$GITHUB_REF_NAME") echo "${HEAD_SHA:-tested}" ;;
  "release view")
    test -d ../published
    echo "${PREVIEW:-true}"
    echo false
    ls ../published ;;
  "release create"|"release upload")
    if [[ "$2" == create ]]; then
      [[ "$*" == *--verify-tag* ]]
      if [[ "$3" == *-* ]]; then
        [[ "$*" == *"--prerelease --latest=false"* ]]
      else
        [[ "$*" != *--prerelease* ]]
      fi
      mkdir ../published
    fi
    for file in "$@"; do
      if [[ -f "$file" ]]; then
        test ! -e "../published/${file##*/}"
        cp "$file" ../published/
      fi
    done ;;
  "release download") mkdir -p "$7"; cp "../published/$5" "$7/" ;;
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
publish() { bash "$root/scripts/publish.sh" "$1"; }
reject() {
  if publish "$1" >rejected.log 2>&1; then
    echo "Unexpected publication for $1" >&2
    exit 1
  fi
}

package "$linux"
reject macos
HEAD_SHA=moved reject linux
echo tampered >> "dist/$linux"
reject linux
test ! -d published
package "$linux"
publish linux
test ! -e "published/$mac"
package "$mac"
PREVIEW=false reject macos
publish macos
echo rebuilt > "dist/$mac"
(cd dist && sha256sum "$mac" > "$mac.sha256")
publish macos
grep -Fxq "$mac" "published/$mac"
rm "published/$mac.sha256"
publish macos
(cd published && sha256sum -c "$linux.sha256" "$mac.sha256")

mv published first
package "$mac"
publish macos
package "$linux"
publish linux
rm "published/$linux"
publish linux
diff -r first published

mv published second
GITHUB_REF_NAME=v1.0.0
reject linux
reject both
test ! -d published
package "$linux" "$mac"
publish both
diff -r first published
echo 'Release tests passed'
