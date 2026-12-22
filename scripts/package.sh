#!/bin/sh
set -eu
name="muxroost-$(uname -s)-$(uname -m)"
mkdir -p "dist/$name"
cp target/release/muxroost README.md example.toml "dist/$name/"
tar -czf "dist/$name.tar.gz" -C dist "$name"
