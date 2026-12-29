#!/bin/sh
set -eu
name=$(sh scripts/package-name.sh)
mkdir -p dist
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
trap 'exit 1' HUP INT TERM
dir="$stage/$name"
mkdir -p "$dir"
sed 's|src="assets/muxroost.svg"|src="muxroost.svg"|' README.md > "$dir/README.md"
# The design mockups and engineering plan live in the source repository.
sed -e 's|](mockups/|](https://github.com/nathapp-io/muxroost/blob/main/mockups/|g' \
    -e 's|](docs/|](https://github.com/nathapp-io/muxroost/blob/main/docs/|g' \
    MASTER_PLAN.md > "$dir/MASTER_PLAN.md"
cp "${CARGO_TARGET_DIR:-target}/release/muxroost" CHANGELOG.md example.toml scripts/install.sh assets/muxroost.svg "$dir/"
cp vendor/vt100/LICENSE "$dir/vt100-LICENSE"
# Package only the distributed adapters, excluding any local edits in extra files.
mkdir -p "$dir/integrations/v1"
cp integrations/README.md "$dir/integrations/"
cp integrations/v1/claude.json integrations/v1/codex.json integrations/v1/muxroost.mjs integrations/v1/status.py "$dir/integrations/v1/"
chmod +x "$dir/install.sh"
if test "$(uname -s)" = Darwin; then
    version=$(sh scripts/version.sh)
    numeric=${version%%[-+]*}
    app="$dir/MuxRoost.app"
    resources="$app/Contents/Resources"
    icons="$stage/MuxRoost.iconset"
    mkdir -p "$app/Contents/MacOS" "$resources" "$icons"
    cp assets/shell-owl.png "$resources/ShellOwlTemplate.png"
    for size in 16 32 128 256 512; do
        sips -Z "$size" assets/muxroost-macos.png --out "$icons/icon_${size}x${size}.png" >/dev/null
        sips -Z "$((size * 2))" assets/muxroost-macos.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
    done
    iconutil -c icns "$icons" -o "$resources/MuxRoost.icns"
    cp "$dir/muxroost" "$app/Contents/MacOS/"
    cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>MuxRoost</string>
<key>CFBundleIdentifier</key><string>io.nathapp.muxroost</string>
<key>CFBundleIconFile</key><string>MuxRoost.icns</string>
<key>CFBundleExecutable</key><string>muxroost</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$numeric</string>
<key>CFBundleVersion</key><string>$numeric</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
EOF
    plutil -lint "$app/Contents/Info.plist"
    codesign --force --sign - "$app"
    codesign --verify "$app"
else
    cp assets/muxroost-busy.svg assets/muxroost-attention.svg assets/muxroost-agent-*.svg "$dir/"
fi
tar -czf "dist/$name.tar.gz" -C "$stage" "$name"
(cd dist && shasum -a 256 "$name.tar.gz" > "$name.tar.gz.sha256")
