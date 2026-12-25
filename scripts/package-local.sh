#!/bin/bash
# P0 ad-hoc local packaging for the single-binary goldendive harness App (free, no Developer ID).
# Usage: scripts/package-local.sh [output-dir]  (default: dist/local)
#
# The main app executable embeds GoldendiveNativeCore plus the input-relay
# worker static library. Normal launch shows the AppKit P0 harness;
# `Goldendive --helper` serves the helper JSONL protocol in a child process of
# the same executable (`--helper --socket [PATH]` serves it over AF_UNIX);
# `Goldendive --relay-worker ...` runs the active 5-tap
# relay worker CLI in-process before AppKit initializes (same bundle/TCC id).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/dist/local}"
APP="$OUT/Goldendive.app"
MAIN_ID="com.goldendive.app"
VERSION="0.1.0"
ARCH="${ARCH:-$(uname -m)}"
MIN_MACOS="14.0"
case "$ARCH" in
  arm64|x86_64) SWIFT_TARGET="$ARCH-apple-macos$MIN_MACOS" ;;
  *) echo "unsupported ARCH: $ARCH (expected arm64 or x86_64)" >&2; exit 1 ;;
esac
CORE_DIR="$ROOT/native/macos-helper/Sources/GoldendiveNativeCore"
HARNESS_DIR="$ROOT/native/macos-app-harness"
RELAY_DIR="$ROOT/native/macos-input-relay"
WORKER_HEADER="$RELAY_DIR/include/gd_worker_entry.h"
APP_BIN="$APP/Contents/MacOS/Goldendive"

BUILD_DIR="$(mktemp -d "${TMPDIR:-/tmp}/goldendive-package.XXXXXX")"
trap 'rm -rf "$BUILD_DIR"' EXIT
RELAY_BUILD="$BUILD_DIR/relay"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

echo "==> Building GoldendiveNativeCore (release static library, $ARCH)"
CORE_SOURCES=("$CORE_DIR"/*.swift)
[ "${#CORE_SOURCES[@]}" -gt 0 ] || { echo "core sources missing: $CORE_DIR" >&2; exit 1; }
swiftc -O -target "$SWIFT_TARGET" -swift-version 6 -module-name GoldendiveNativeCore \
  -emit-library -static \
  -emit-module -emit-module-path "$BUILD_DIR/GoldendiveNativeCore.swiftmodule" \
  "${CORE_SOURCES[@]}" \
  -o "$BUILD_DIR/libGoldendiveNativeCore.a"

echo "==> Building relay worker static library ($ARCH; reuses worker Makefile sources)"
make -C "$RELAY_DIR" worker-lib BUILD="$RELAY_BUILD" ARCH="$ARCH" MIN_MACOS="$MIN_MACOS"

echo "==> Compiling single-binary harness + embedded helper/relay worker (AppKit)"
HARNESS_SOURCES=("$HARNESS_DIR"/*.swift)
[ "${#HARNESS_SOURCES[@]}" -gt 0 ] || { echo "harness sources missing: $HARNESS_DIR" >&2; exit 1; }
swiftc -O -target "$SWIFT_TARGET" -I "$BUILD_DIR" -L "$BUILD_DIR" -lGoldendiveNativeCore \
  -L "$RELAY_BUILD" -lGoldendiveWorker \
  -import-objc-header "$WORKER_HEADER" \
  -framework AppKit -framework AVFoundation \
  -framework ApplicationServices -framework CoreGraphics \
  -framework Foundation -framework CoreFoundation \
  -framework Security -framework IOKit -framework Carbon \
  "${HARNESS_SOURCES[@]}" \
  -o "$APP_BIN"
chmod +x "$APP_BIN"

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
  <key>LSMinimumSystemVersion</key><string>$MIN_MACOS</string>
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
HEALTH_REPLY="$(printf '%s\n' '{"id":1,"op":"health"}' | "$APP_BIN" --helper 2>/dev/null)"
printf '%s\n' "$HEALTH_REPLY"
grep -Eq '"ok":true' <<<"$HEALTH_REPLY" || { echo "embedded --helper failed: reply missing ok:true" >&2; exit 1; }
grep -Eq '"accessibility":(true|false)' <<<"$HEALTH_REPLY" || { echo "embedded --helper failed: reply missing accessibility boolean" >&2; exit 1; }
grep -Eq '"screenRecording":(true|false)' <<<"$HEALTH_REPLY" || { echo "embedded --helper failed: reply missing screenRecording boolean" >&2; exit 1; }

if command -v python3 >/dev/null 2>&1; then
  echo "==> Smoke testing embedded helper socket mode (--helper --socket)"
  python3 "$ROOT/native/macos-helper/scripts/smoke.py" --socket-only --helper "$APP_BIN" \
    || { echo "embedded --helper --socket smoke failed" >&2; exit 1; }
else
  echo "==> Skipping embedded helper socket smoke (python3 not found)"
fi

echo "==> Smoke testing relay worker mode (offline help/status/dry-run)"
WORKER_HELP="$("$APP_BIN" --relay-worker --help 2>/dev/null)"
grep -q 'macos-input-relay-worker' <<<"$WORKER_HELP" || { echo "embedded --relay-worker --help failed: usage missing" >&2; exit 1; }
WORKER_STATUS="$("$APP_BIN" --relay-worker --status --json 2>/dev/null)" || {
  echo "embedded --relay-worker --status --json failed" >&2; exit 1; }
grep -q '"schema":"goldendive.input-relay.status.v1"' <<<"$WORKER_STATUS" || { echo "relay worker status missing schema" >&2; exit 1; }
grep -q '"ok":true' <<<"$WORKER_STATUS" || { echo "relay worker status missing ok:true" >&2; exit 1; }
grep -q '"require_confirmation":false' <<<"$WORKER_STATUS" || { echo "relay worker status missing require_confirmation field" >&2; exit 1; }
grep -q '"confirmation_pending":false' <<<"$WORKER_STATUS" || { echo "relay worker status missing confirmation_pending field" >&2; exit 1; }
WORKER_DRY="$("$APP_BIN" --relay-worker --run --once --dry-run --json \
  --whitelist 'pid=4242,start_sec=1,start_usec=2,id=com.example.sender' \
  --simulate 'type=keydown,tap=3,f41=4242,keycode=0x00,sender_pid=4242,sender_start_sec=1,sender_start_usec=2,sender_id=com.example.sender' \
  2>/dev/null)" || { echo "embedded --relay-worker dry-run failed" >&2; exit 1; }
grep -q '"schema":"goldendive.input-relay.run.v1"' <<<"$WORKER_DRY" || { echo "relay worker dry-run missing schema" >&2; exit 1; }
grep -q '"ok":true' <<<"$WORKER_DRY" || { echo "relay worker dry-run missing ok:true" >&2; exit 1; }
grep -q '"decision":"relay"' <<<"$WORKER_DRY" || { echo "relay worker dry-run missing relay decision" >&2; exit 1; }

echo "==> Staged $APP"
echo "Bundle id: $MAIN_ID (helper via --helper, relay worker via --relay-worker); launch with: open \"$APP\""
