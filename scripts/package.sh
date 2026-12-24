#!/bin/sh
set -eu
name="muxroost-$(uname -s)-$(uname -m)"
mkdir -p dist
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
trap 'exit 1' HUP INT TERM
dir="$stage/$name"
mkdir -p "$dir"
cp target/release/muxroost README.md CHANGELOG.md MASTER_PLAN.md example.toml scripts/install.sh assets/muxroost.svg "$dir/"
cp -R integrations "$dir/"
chmod +x "$dir/install.sh"
if test "$(uname -s)" = Darwin; then
    version=$(sh scripts/version.sh)
    numeric=${version%%[-+]*}
    app="$dir/MuxRoost.app"
    mkdir -p "$app/Contents/MacOS"
    cp "$dir/muxroost" "$app/Contents/MacOS/"
    cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>MuxRoost</string>
<key>CFBundleIdentifier</key><string>io.nathapp.muxroost</string>
<key>CFBundleExecutable</key><string>muxroost</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$numeric</string>
<key>CFBundleVersion</key><string>$numeric</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
EOF
    plutil -lint "$app/Contents/Info.plist"
    codesign --force --sign - "$app"
    codesign --verify "$app"
fi
tar -czf "dist/$name.tar.gz" -C "$stage" "$name"
(cd dist && shasum -a 256 "$name.tar.gz" > "$name.tar.gz.sha256")
