#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked -j 4
bundle='out/Switchback Atlas.app'
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
if [[ ! -f out/Atlas.icns || scripts/icon.swift -nt out/Atlas.icns ]]; then
    swift scripts/icon.swift out/Atlas.iconset
    iconutil -c icns out/Atlas.iconset -o out/Atlas.icns
fi
cp out/Atlas.icns assets/LICENCE.txt "$bundle/Contents/Resources/"
cp scripts/Info.plist "$bundle/Contents/Info.plist"
cp target/release/switchback-native "$bundle/Contents/MacOS/Switchback"
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
echo "Built $bundle"
