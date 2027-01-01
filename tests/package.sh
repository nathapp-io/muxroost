#!/bin/sh
# Verify the archive produced by scripts/package.sh without touching a user's install.
set -eu
name=$(sh scripts/package-name.sh)
(cd dist && shasum -a 256 -c "$name.tar.gz.sha256")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
tar -xzf "dist/$name.tar.gz" -C "$work"
pkg="$work/$name"
cmp "${CARGO_TARGET_DIR:-target}/release/muxroost" "$pkg/muxroost"
test "$("$pkg/muxroost" --version)" = "muxroost $(sh scripts/version.sh)"
test -x "$pkg/install.sh"
cmp example.toml "$pkg/example.toml"
test ! -e "$pkg/muxroost.toml"
for file in README.md v1/claude.json v1/codex.json v1/muxroost.mjs v1/status.py; do
    cmp "integrations/$file" "$pkg/integrations/$file"
done
test "$(find "$pkg/integrations" -type f | wc -l)" -eq 5
python3 - "$pkg" <<'PYDOC'
from pathlib import Path
import re
import sys

root = Path(sys.argv[1])
for doc in root.rglob("*.md"):
    for target in re.findall(r"\]\(([^)]+)\)", doc.read_text(encoding="utf-8")):
        if target.startswith(("https://", "http://", "#")):
            continue
        if not (doc.parent / target.split("#")[0]).exists():
            sys.exit(f"Missing packaged link in {doc.name}: {target}")
PYDOC
export HOME="$work/test home" XDG_DATA_HOME="$work/test data"
mkdir -p "$HOME"
for pass in clean reinstall; do
    echo "Testing $pass"
    # A reinstall must replace the app, not merge into it.
    if [ "$pass" = reinstall ] && [ "$(uname -s)" = Darwin ]; then
        touch "$HOME/Applications/MuxRoost.app/Contents/Resources/stale"
    fi
    "$pkg/install.sh"
    case "$(uname -s)" in
        Linux)
            binary="$HOME/.local/bin/muxroost"
            launcher="$XDG_DATA_HOME/applications/muxroost.desktop"
            grep -Fx "Exec=\"$binary\"" "$launcher"
            for icon in muxroost.svg muxroost-busy.svg muxroost-attention.svg; do
                cmp "assets/$icon" "$XDG_DATA_HOME/icons/hicolor/scalable/apps/$icon"
            done
            for agent in codex claude opencode nax; do
                for suffix in "" -attention; do
                    icon="muxroost-agent-$agent$suffix.svg"
                    cmp "assets/$icon" "$XDG_DATA_HOME/icons/hicolor/scalable/apps/$icon"
                done
            done
            ;;
        Darwin)
            app="$HOME/Applications/MuxRoost.app"
            binary="$app/Contents/MacOS/muxroost"
            test ! -e "$app/Contents/Resources/stale"
            test ! -e "$HOME/Applications/.MuxRoost.app.new"
            test ! -e "$HOME/Applications/.MuxRoost.app.old"
            codesign --verify --strict "$app"
            codesign -dv "$app" 2>&1 | grep -F 'Signature=adhoc'
            plutil -lint "$app/Contents/Info.plist"
            test "$(plutil -extract CFBundleIconFile raw "$app/Contents/Info.plist")" = MuxRoost.icns
            test -s "$app/Contents/Resources/MuxRoost.icns"
            cmp assets/shell-owl.png "$app/Contents/Resources/ShellOwlTemplate.png"
            cmp "$pkg/MuxRoost.app/Contents/MacOS/muxroost" "$binary"
            test "$(plutil -extract LSMinimumSystemVersion raw "$app/Contents/Info.plist")" = 11.0
            if test "${1:-}" = --universal; then
                archs=$(lipo -archs "$binary")
                for arch in arm64 x86_64; do
                    case " $archs " in *" $arch "*) ;; *) exit 1 ;; esac
                    codesign --verify --strict --architecture "$arch" "$app"
                    test "$(otool -arch "$arch" -l "$binary" | awk '/minos|^ *version [0-9]/ {print $2; exit}')" = 11.0
                done
            fi
            ;;
        *) exit 1 ;;
    esac
    test -x "$binary"
    if [ "$(uname -s)" = Linux ]; then cmp "$pkg/muxroost" "$binary"; fi
done
# A write that stops part way, as on a full disk, must leave the old file whole.
if [ "$(uname -s)" = Linux ]; then
    REAL_INSTALL=$(command -v install)
    export REAL_INSTALL
    mkdir "$work/stubs-launcher" "$work/stubs-icon"
    printf '#!/bin/sh\necho partial\nexit 1\n' > "$work/stubs-launcher/cat"
    cat > "$work/stubs-icon/install" <<'EOF'
#!/bin/sh
for target; do :; done
case $target in
    *.svg*)
        echo partial > "$target"
        exit 1
        ;;
esac
exec "$REAL_INSTALL" "$@"
EOF
    chmod +x "$work/stubs-launcher/cat" "$work/stubs-icon/install"
    icon="$XDG_DATA_HOME/icons/hicolor/scalable/apps/muxroost.svg"
    cp "$launcher" "$work/launcher.before"
    for stubs in stubs-launcher stubs-icon; do
        echo "Testing a failed write: $stubs"
        if PATH="$work/$stubs:$PATH" "$pkg/install.sh"; then exit 1; fi
        cmp "$work/launcher.before" "$launcher"
        cmp assets/muxroost.svg "$icon"
        test -z "$(find "$HOME" "$XDG_DATA_HOME" -name '*.new')"
    done
fi
if [ "${1:-}" = --desktop ]; then
    # Use the same managed X11 desktop as the focus tests.
    openbox --sm-disable &
    wm=$!
    trap 'kill "$wm" 2>/dev/null || true; rm -rf "$work"' EXIT
    timeout 10 sh -c 'until xprop -root _NET_SUPPORTING_WM_CHECK | grep -q "window id #"; do sleep 0.1; done'
    python3 -B tests/soak.py "$binary" --seconds 10 --x11
fi
