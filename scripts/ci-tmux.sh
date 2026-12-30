#!/bin/sh
# Install tmux on a macOS CI runner. Homebrew has no tmux package for Intel
# Macs, so build pinned sources there. Usage: ci-tmux.sh DIRECTORY
set -eu
bin=${1:?Name the directory for the tmux executable}
command -v tmux >/dev/null && exit 0
if test "$(uname -m)" != x86_64; then
    brew install tmux
    exit 0
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
cd "$work"
# The checksums match the ones Homebrew publishes for these releases.
fetch() {
    curl -fsSL --retry 3 -o "$2" "$1"
    echo "$3  $2" | shasum -a 256 -c -
    tar -xzf "$2"
}
fetch https://github.com/libevent/libevent/releases/download/release-2.1.13-stable/libevent-2.1.13-stable.tar.gz \
    libevent.tar.gz f7e9383b8c0baa81b687e5b5eecc01beefaf1b19b64151d95ed61647fe7a315c
fetch https://github.com/tmux/tmux/releases/download/3.8a/tmux-3.8a.tar.gz \
    tmux.tar.gz fabf29af2d69e2760f3d07aed912f281907290a25ec4459e31e4b8cff154d0c9

jobs=$(sysctl -n hw.ncpu)
cd "$work/libevent-2.1.13-stable"
./configure --prefix="$work/deps" --disable-shared --disable-openssl \
    --disable-samples --disable-libevent-regress > "$work/log" 2>&1 || { tail -40 "$work/log"; exit 1; }
{ make -j"$jobs" && make install; } > "$work/log" 2>&1 || { tail -40 "$work/log"; exit 1; }
cd "$work/tmux-3.8a"
PKG_CONFIG_PATH="$work/deps/lib/pkgconfig" CPPFLAGS="-I$work/deps/include" LDFLAGS="-L$work/deps/lib" \
    ./configure --disable-utf8proc --disable-jemalloc > "$work/log" 2>&1 || { tail -40 "$work/log"; exit 1; }
make -j"$jobs" > "$work/log" 2>&1 || { tail -40 "$work/log"; exit 1; }
if test -w "$bin"; then install -m755 tmux "$bin/tmux"; else sudo install -m755 tmux "$bin/tmux"; fi
"$bin/tmux" -V
