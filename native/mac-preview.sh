#!/bin/sh
# A local development bundle with an independent identifier and no Apple upload.
set -eu
cd "$(dirname "$0")"
app="$PWD/Open Play Rust Preview.app"
if [ -e "$app" ]; then
    echo "Move the existing preview aside before building another copy." >&2
    exit 1
fi
cargo build --locked --release -j 4
stage=$(mktemp -d "$PWD/target/preview.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
bundle="$stage/Open Play Rust Preview.app"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
cp target/release/open-play "$bundle/Contents/MacOS/open-play"
cp ../desktop/assets/open-play.icns "$bundle/Contents/Resources/OpenPlay.icns"
cp ../prototype/vendor/libebur128/COPYING "$bundle/Contents/Resources/libebur128-COPYING"
cat > "$bundle/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>open-play</string>
<key>CFBundleIdentifier</key><string>dj.openplay.rust-preview</string>
<key>CFBundleName</key><string>Open Play Rust Preview</string>
<key>CFBundleIconFile</key><string>OpenPlay.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$bundle/Contents/Info.plist"
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
mv "$bundle" "$app"
echo "$app"
