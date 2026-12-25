#!/bin/bash
# P0 ad-hoc local packaging for the single-binary goldendive harness App (free, no Developer ID).
# Usage: scripts/package-local.sh [output-dir]  (default: dist/local)
#
# The main app executable embeds GoldendiveNativeCore. Normal launch shows the
# AppKit P0 harness; `Goldendive --helper` serves the helper JSONL protocol in a
# child process of the same executable (same bundle/cdhash, unified TCC identity).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/dist/local}"
APP="$OUT/Goldendive.app"
MAIN_ID="com.goldendive.app"
VERSION="0.1.0"
CORE_DIR="$ROOT/native/macos-helper/Sources/GoldendiveNativeCore"
HARNESS_SRC="$ROOT/native/macos-app-harness/main.swift"

source "$HOME/.cargo/env" 2>/dev/null || true

BUILD_DIR="$(mktemp -d "${TMPDIR:-/tmp}/goldendive-package.XXXXXX")"
trap 'rm -rf "$BUILD_DIR"' EXIT

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

echo "==> Building GoldendiveNativeCore (release static library)"
CORE_SOURCES=("$CORE_DIR"/*.swift)
[ "${#CORE_SOURCES[@]}" -gt 0 ] || { echo "core sources missing: $CORE_DIR" >&2; exit 1; }
swiftc -O -swift-version 6 -module-name GoldendiveNativeCore \
  -emit-library -static \
  -emit-module -emit-module-path "$BUILD_DIR/GoldendiveNativeCore.swiftmodule" \
  "${CORE_SOURCES[@]}" \
  -o "$BUILD_DIR/libGoldendiveNativeCore.a"

echo "==> Compiling single-binary harness + embedded helper (AppKit)"
swiftc -O -I "$BUILD_DIR" -L "$BUILD_DIR" -lGoldendiveNativeCore \
  -framework AppKit -framework AVFoundation \
  -framework ApplicationServices -framework CoreGraphics \
  "$HARNESS_SRC" \
  -o "$APP/Contents/MacOS/Goldendive"
chmod +x "$APP/Contents/MacOS/Goldendive"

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

[ ! -e "$APP/Contents/Helpers" ] || { echo "unexpected nested helper directory staged" >&2; exit 1; }

echo "==> Ad-hoc signing (free local identity; TCC may need re-grant after rebuild)"
codesign --force --sign - --identifier "$MAIN_ID" "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"

echo "==> Smoke testing embedded helper (--helper JSONL health)"
HEALTH_REPLY="$(printf '%s\n' '{"id":1,"op":"health"}' | "$APP/Contents/MacOS/Goldendive" --helper 2>/dev/null)"
printf '%s\n' "$HEALTH_REPLY"
grep -Eq '"ok":true' <<<"$HEALTH_REPLY" || { echo "embedded --helper failed: reply missing ok:true" >&2; exit 1; }
grep -Eq '"accessibility":(true|false)' <<<"$HEALTH_REPLY" || { echo "embedded --helper failed: reply missing accessibility boolean" >&2; exit 1; }
grep -Eq '"screenRecording":(true|false)' <<<"$HEALTH_REPLY" || { echo "embedded --helper failed: reply missing screenRecording boolean" >&2; exit 1; }

echo "==> Staged $APP"
echo "Bundle id: $MAIN_ID (helper served by the same executable via --helper); launch with: open \"$APP\""
