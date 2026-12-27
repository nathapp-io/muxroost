#!/bin/sh
set -eu
cd "$(dirname "$0")"
case "$(uname -s)" in
 Linux)
    bindir="$HOME/.local/bin"
    shared="${XDG_DATA_HOME:-$HOME/.local/share}"
    mkdir -p "$bindir" "$shared/applications" "$shared/icons/hicolor/scalable/apps"
    install -m755 muxroost "$bindir/muxroost.new"
    mv -f "$bindir/muxroost.new" "$bindir/muxroost"
    for icon in muxroost.svg muxroost-busy.svg muxroost-attention.svg muxroost-agent-*.svg; do
        install -m644 "$icon" "$shared/icons/hicolor/scalable/apps/$icon"
    done
    cat > "$shared/applications/muxroost.desktop" <<EOF
[Desktop Entry]
Name=MuxRoost
Comment=Monitor local and SSH tmux sessions
Type=Application
Exec="$bindir/muxroost"
Icon=muxroost
Terminal=false
Categories=Development;Utility;
EOF
    echo "Installed $bindir/muxroost. Open MuxRoost from Applications."
    ;;
 Darwin)
    mkdir -p "$HOME/Applications"
    ditto MuxRoost.app "$HOME/Applications/MuxRoost.app"
    echo "Installed $HOME/Applications/MuxRoost.app"
    ;;
 *) exit 1 ;;
esac
