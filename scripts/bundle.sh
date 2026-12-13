#!/bin/sh
# Builds Containerize.app (release build + icon) in target/release/.
#
#   scripts/bundle.sh            build the app
#   scripts/bundle.sh --icon     also redraw the icon from tools/icon/make_icon.swift
set -eu
cd "$(dirname "$0")/.."

if [ "${1:-}" = "--icon" ] || [ ! -f assets/Containerize.icns ]; then
    work="$(mktemp -d)"
    swift tools/icon/make_icon.swift "$work/Containerize.iconset" assets/icon-1024.png
    iconutil -c icns "$work/Containerize.iconset" -o assets/Containerize.icns
    rm -rf "$work"
fi

cargo build --release
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
app="target/release/Containerize.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/containerize "$app/Contents/MacOS/containerize"
cp assets/Containerize.icns "$app/Contents/Resources/Containerize.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Containerize</string>
    <key>CFBundleDisplayName</key><string>Containerize</string>
    <key>CFBundleIdentifier</key><string>local.containerize.Containerize</string>
    <key>CFBundleExecutable</key><string>containerize</string>
    <key>CFBundleIconFile</key><string>Containerize</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>15.0</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
PLIST
# Ad-hoc signature so macOS runs it locally without complaint.
codesign --force --sign - "$app" >/dev/null 2>&1 || true
echo "Built $app"
echo "Open it with:  open $app   (or drag it into /Applications)"
