#!/bin/bash
# Builds the game as an app for Macs with Apple silicon, and a zip of it to share.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=12.0
cargo build --release --locked -p game --target aarch64-apple-darwin
bundle='out/Freeroam.app'
rm -rf "$bundle"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
if [[ ! -f out/Atlas.icns || scripts/icon.swift -nt out/Atlas.icns ]]; then
    swift scripts/icon.swift out/Atlas.iconset
    iconutil -c icns out/Atlas.iconset -o out/Atlas.icns
fi
cp out/Atlas.icns assets/LICENCE.txt "$bundle/Contents/Resources/"
cp scripts/Game.plist "$bundle/Contents/Info.plist"
cp target/aarch64-apple-darwin/release/freeroam "$bundle/Contents/MacOS/"
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
rm -f out/Freeroam-mac.zip
ditto -c -k --keepParent "$bundle" out/Freeroam-mac.zip
echo "Built $bundle and out/Freeroam-mac.zip"
