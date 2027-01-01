#!/bin/sh
set -eu
cd "$(dirname "$0")"
case "$(uname -s)" in
 Linux)
    bindir="$HOME/.local/bin"
    shared="${XDG_DATA_HOME:-$HOME/.local/share}"
    mkdir -p "$bindir" "$shared/applications" "$shared/icons/hicolor/scalable/apps"
    # Each file is written beside its place and renamed over it, so that a full
    # disk cannot leave a partial one behind.
    new=
    trap 'if [ -n "$new" ]; then rm -f "$new"; fi' EXIT
    trap 'exit 1' HUP INT TERM
    new="$bindir/muxroost.new"
    install -m755 muxroost "$new"
    mv -f "$new" "$bindir/muxroost"
    for icon in muxroost.svg muxroost-busy.svg muxroost-attention.svg muxroost-agent-*.svg; do
        new="$shared/icons/hicolor/scalable/apps/$icon.new"
        install -m644 "$icon" "$new"
        mv -f "$new" "${new%.new}"
    done
    new="$shared/applications/muxroost.desktop.new"
    cat > "$new" <<EOF
[Desktop Entry]
Name=MuxRoost
Comment=Monitor local and SSH tmux sessions
Type=Application
Exec="$bindir/muxroost"
Icon=muxroost
Terminal=false
Categories=Development;Utility;
EOF
    mv -f "$new" "${new%.new}"
    echo "Installed $bindir/muxroost. Open MuxRoost from Applications."
    ;;
 Darwin)
    apps="$HOME/Applications"
    app="$apps/MuxRoost.app"
    new="$apps/.MuxRoost.app.new"
    old="$apps/.MuxRoost.app.old"
    # However the script ends, put the old app back if no app took its place.
    restore() {
        if [ ! -e "$app" ] && [ -e "$old" ]; then mv "$old" "$app"; fi
        rm -rf "$new"
    }
    trap restore EXIT
    trap 'exit 1' HUP INT TERM
    mkdir -p "$apps"
    # An interrupted install can leave the only good copy in $old.
    if [ ! -e "$app" ] && [ -e "$old" ]; then mv "$old" "$app"; fi
    rm -rf "$new" "$old"
    ditto MuxRoost.app "$new"
    codesign --verify --strict "$new"
    if [ -e "$app" ]; then mv "$app" "$old"; fi
    mv "$new" "$app"
    # The new app is in place, so a leftover copy is not a failed install.
    rm -rf "$old" || echo "Warning: could not remove $old" >&2
    echo "Installed $app"
    ;;
 *) exit 1 ;;
esac
