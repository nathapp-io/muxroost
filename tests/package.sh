#!/bin/sh
# Verify the archive produced by scripts/package.sh without touching a user's install.
set -eu
name="muxroost-$(uname -s)-$(uname -m)"
(cd dist && shasum -a 256 -c "$name.tar.gz.sha256")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
tar -xzf "dist/$name.tar.gz" -C "$work"
pkg="$work/$name"
cmp target/release/muxroost "$pkg/muxroost"
test -x "$pkg/install.sh"
test -f "$pkg/integrations/v1/muxroost.mjs"
export HOME="$work/test home" XDG_DATA_HOME="$work/test data"
mkdir -p "$HOME"
for pass in clean reinstall; do
    echo "Testing $pass"
    "$pkg/install.sh"
    case "$(uname -s)" in
        Linux)
            binary="$HOME/.local/bin/muxroost"
            launcher="$XDG_DATA_HOME/applications/muxroost.desktop"
            grep -Fx "Exec=\"$binary\"" "$launcher"
            cmp "$pkg/muxroost.svg" "$XDG_DATA_HOME/icons/hicolor/scalable/apps/muxroost.svg"
            ;;
        Darwin)
            app="$HOME/Applications/MuxRoost.app"
            binary="$app/Contents/MacOS/muxroost"
            codesign --verify --strict "$app"
            codesign -dv "$app" 2>&1 | grep -F 'Signature=adhoc'
            plutil -lint "$app/Contents/Info.plist"
            cmp "$pkg/MuxRoost.app/Contents/MacOS/muxroost" "$binary"
            ;;
        *) exit 1 ;;
    esac
    test -x "$binary"
    if [ "$(uname -s)" = Linux ]; then cmp "$pkg/muxroost" "$binary"; fi
done
if [ "${1:-}" = --desktop ]; then
    # Use the same managed X11 desktop as the focus tests.
    openbox --sm-disable &
    wm=$!
    trap 'kill "$wm" 2>/dev/null || true; rm -rf "$work"' EXIT
    timeout 10 sh -c 'until xprop -root _NET_SUPPORTING_WM_CHECK | grep -q "window id #"; do sleep 0.1; done'
    python3 -B tests/soak.py "$binary" --seconds 300 --x11
fi
