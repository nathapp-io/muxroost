#!/bin/sh
# Build one macOS executable for Apple silicon and Intel at target/release/muxroost.
set -eu
cd "$(dirname "$0")/.."
test "$(uname -s)" = Darwin || { echo "Run this on macOS" >&2; exit 1; }
target=${CARGO_TARGET_DIR:-target}
# Keep in step with LSMinimumSystemVersion in package.sh.
export MACOSX_DEPLOYMENT_TARGET=11.0
for arch in aarch64 x86_64; do
    cargo build --release --locked --target "$arch-apple-darwin"
done
mkdir -p "$target/release"
lipo -create \
    "$target/aarch64-apple-darwin/release/muxroost" \
    "$target/x86_64-apple-darwin/release/muxroost" \
    -output "$target/release/muxroost.new"
# Not with -verify_arch, which lipo refused on one Mac that builds fine otherwise.
archs=$(lipo -archs "$target/release/muxroost.new")
for arch in arm64 x86_64; do
    case " $archs " in
        *" $arch "*) ;;
        *) echo "The universal build lacks $arch" >&2; exit 1 ;;
    esac
done
# A rename keeps a running copy of the previous build intact.
mv -f "$target/release/muxroost.new" "$target/release/muxroost"
