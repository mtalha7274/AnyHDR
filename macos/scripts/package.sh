#!/usr/bin/env bash
# Build a universal (Apple Silicon + Intel) AnyHDR.app, ad-hoc signed, zipped.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="${1:-0.2.0}"
swift build -c release --arch arm64 --arch x86_64
BIN="$(swift build -c release --arch arm64 --arch x86_64 --show-bin-path)/AnyHDRMac"
APP=dist/AnyHDR.app
rm -rf dist && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/AnyHDR"
sed "s/__VERSION__/$VERSION/g" Info.plist > "$APP/Contents/Info.plist"
iconutil -c icns ../assets/icon/AppIcon.iconset -o "$APP/Contents/Resources/AppIcon.icns"
# Ad-hoc signature (no Apple Developer ID yet): Gatekeeper asks once, see docs/MACOS.md.
# The explicit designated requirement (bundle identifier instead of the default
# per-build code hash) lets macOS keep the screen-recording permission across
# updates. A Developer ID signature will replace this for public releases.
ID=io.github.mtalha7274.anyhdr
codesign --force --sign - --identifier "$ID" --timestamp=none \
  --requirements "=designated => identifier \"$ID\"" "$APP"
codesign --display --requirements - "$APP"
codesign --verify --verbose "$APP"
ditto -c -k --keepParent "$APP" "dist/AnyHDR-v$VERSION-macos.zip"
echo "Created macos/dist/AnyHDR-v$VERSION-macos.zip"
