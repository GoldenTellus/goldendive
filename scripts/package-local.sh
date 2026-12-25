#!/bin/bash
# P0 ad-hoc local packaging for goldendive helper + local harness (free, no Developer ID).
# Usage: scripts/package-local.sh [output-dir]  (default: dist/local)
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/dist/local}"
APP="$OUT/Goldendive.app"
HELPER_APP="$APP/Contents/Helpers/GoldendiveNative.app"
MAIN_ID="com.goldendive.app"
HELPER_ID="com.goldendive.helper"
VERSION="0.1.0"

source "$HOME/.cargo/env" 2>/dev/null || true
echo "==> Building GoldendiveNative helper (release)"
swift build -c release --package-path "$ROOT/native/macos-helper" >/dev/null
HELPER_BIN="$ROOT/native/macos-helper/.build/release/GoldendiveNative"
[ -x "$HELPER_BIN" ] || { echo "helper binary missing: $HELPER_BIN" >&2; exit 1; }

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" \
  "$HELPER_APP/Contents/MacOS" "$HELPER_APP/Contents/Resources"

echo "==> Compiling P0 local harness (AppKit) and staging bundles"
swiftc -O -framework AppKit "$ROOT/native/macos-app-harness/main.swift" \
  -o "$APP/Contents/MacOS/Goldendive"
cp "$HELPER_BIN" "$HELPER_APP/Contents/MacOS/GoldendiveNative"
chmod +x "$APP/Contents/MacOS/Goldendive" "$HELPER_APP/Contents/MacOS/GoldendiveNative"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>$MAIN_ID</string>
  <key>CFBundleName</key><string>Goldendive</string>
  <key>CFBundleDisplayName</key><string>Goldendive</string>
  <key>CFBundleExecutable</key><string>Goldendive</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>goldendive P0 local harness requests microphone access to verify voice input permissions.</string>
  <key>NSAppleEventsUsageDescription</key><string>goldendive P0 local harness uses local diagnostics only.</string>
  <key>NSPrincipalClass</key><string>NSApplication</string>
</dict></plist>
PLIST

cat > "$HELPER_APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>$HELPER_ID</string>
  <key>CFBundleName</key><string>GoldendiveNative</string>
  <key>CFBundleExecutable</key><string>GoldendiveNative</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST

echo "==> Ad-hoc signing (free local identity; TCC may need re-grant after rebuild)"
codesign --force --sign - --identifier "$HELPER_ID" "$HELPER_APP"
codesign --force --sign - --identifier "$MAIN_ID" "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"
echo "==> Staged $APP"
echo "Bundle id: $MAIN_ID (helper $HELPER_ID); launch with: open \"$APP\""
