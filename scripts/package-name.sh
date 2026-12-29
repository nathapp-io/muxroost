#!/bin/sh
# Name the archive after the executable that was built, not the build machine.
set -eu
cd "$(dirname "$0")/.."
arch=$(uname -m)
if test "$(uname -s)" = Darwin; then
    archs=$(lipo -archs "${CARGO_TARGET_DIR:-target}/release/muxroost")
    case "$archs" in
        *' '*) arch=universal ;;
        *) arch=$archs ;;
    esac
fi
echo "muxroost-$(uname -s)-$arch"
