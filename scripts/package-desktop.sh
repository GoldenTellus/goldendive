#!/bin/bash
# Local ad-hoc packaging for the real Tauri/React desktop app with its native
# helper sidecar. Free (no Developer ID); rebuilds change the ad-hoc signature
# and may require re-granting macOS TCC permissions.
#
# Usage: scripts/package-desktop.sh [--debug|--release] [output-dir]
#   default profile: release
#   default output:  dist/desktop/Goldendive.app
#   env GOLDENDIVE_PROFILE=debug|release also selects the profile.
#
# The helper sidecar is built as `native/macos-helper` product GoldendiveNative
# and copied to Contents/MacOS/goldendive-helper. The Tauri helper lifecycle
# manager resolves this sibling automatically (or GOLDENDIVE_HELPER_BIN can
# override it for development).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PROFILE="${GOLDENDIVE_PROFILE:-release}"
OUT=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --debug) PROFILE="debug"; shift ;;
    --release) PROFILE="release"; shift ;;
    -h|--help)
      sed -n '1,14p' "$0"; exit 0 ;;
    -*)
      echo "unknown option: $1" >&2; exit 2 ;;
    *)
      if [ -n "$OUT" ]; then echo "unexpected extra argument: $1" >&2; exit 2; fi
      OUT="$1"; shift ;;
  esac
done
case "$PROFILE" in debug|release) ;; *) echo "invalid profile: $PROFILE" >&2; exit 2 ;; esac
if [ -z "$OUT" ]; then
  OUT="$ROOT/dist/desktop"
elif [ "${OUT#/}" = "$OUT" ]; then
  OUT="$(pwd)/$OUT"
fi
OUT="${OUT%/}"
APP="$OUT/Goldendive.app"
MAIN_ID="com.goldendive.app"
DESKTOP_DIR="$ROOT/apps/desktop"
TAURI_DIR="$DESKTOP_DIR/src-tauri"
HELPER_PKG="$ROOT/native/macos-helper"
HELPER_SRC="$HELPER_PKG/.build/release/GoldendiveNative"
SIDECAR_NAME="goldendive-helper"

for tool in swift cargo npm npx codesign; do
  command -v "$tool" >/dev/null 2>&1 || { echo "required tool not found: $tool" >&2; exit 1; }
done

echo "==> Building native helper sidecar (GoldendiveNative, release)"
swift build -c release --package-path "$HELPER_PKG" --product GoldendiveNative
[ -x "$HELPER_SRC" ] || { echo "helper binary missing after swift build: $HELPER_SRC" >&2; exit 1; }

echo "==> Preparing desktop frontend dependencies"
cd "$DESKTOP_DIR"
if [ ! -d node_modules ]; then
  npm ci
fi

echo "==> Building Tauri app bundle (profile=$PROFILE)"
TAURI_ARGS=(build --bundles app)
if [ "$PROFILE" = "debug" ]; then
  TAURI_ARGS+=(--debug)
fi
npx tauri "${TAURI_ARGS[@]}"

TARGET_DIR="${CARGO_TARGET_DIR:-$TAURI_DIR/target}"
case "$TARGET_DIR" in
  /*) ;;
  *) TARGET_DIR="$TAURI_DIR/$TARGET_DIR" ;;
esac
BUNDLE_DIR="$TARGET_DIR/$PROFILE/bundle/macos"
shopt -s nullglob
BUILT_APPS=("$BUNDLE_DIR"/*.app)
shopt -u nullglob
[ "${#BUILT_APPS[@]}" -gt 0 ] || { echo "Tauri app bundle not found under $BUNDLE_DIR" >&2; exit 1; }
BUILT_APP="${BUILT_APPS[0]}"

echo "==> Staging $APP"
mkdir -p "$OUT"
rm -rf "$APP"
cp -R "$BUILT_APP" "$APP"

echo "==> Bundling helper sidecar ($SIDECAR_NAME)"
cp "$HELPER_SRC" "$APP/Contents/MacOS/$SIDECAR_NAME"
chmod 755 "$APP/Contents/MacOS/$SIDECAR_NAME"

EXE_NAME="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$APP/Contents/Info.plist")"
[ -x "$APP/Contents/MacOS/$EXE_NAME" ] || { echo "bundle main executable missing: $EXE_NAME" >&2; exit 1; }
/usr/libexec/PlistBuddy -c 'Print :NSMicrophoneUsageDescription' "$APP/Contents/Info.plist" >/dev/null \
  || { echo "bundle Info.plist is missing NSMicrophoneUsageDescription" >&2; exit 1; }
/usr/libexec/PlistBuddy -c 'Print :NSAppleEventsUsageDescription' "$APP/Contents/Info.plist" >/dev/null \
  || { echo "bundle Info.plist is missing NSAppleEventsUsageDescription" >&2; exit 1; }

echo "==> Ad-hoc signing helper sidecar and app bundle"
codesign --force --sign - --identifier "$MAIN_ID" "$APP/Contents/MacOS/$SIDECAR_NAME"
codesign --force --deep --sign - --identifier "$MAIN_ID" "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"

echo "==> Smoke testing bundled helper sidecar (stdio health)"
HEALTH_REPLY="$(printf '%s\n' '{"id":1,"op":"health"}' | "$APP/Contents/MacOS/$SIDECAR_NAME" 2>/dev/null)"
printf '%s\n' "$HEALTH_REPLY"
grep -Eq '"ok":true' <<<"$HEALTH_REPLY" || { echo "helper health failed: reply missing ok:true" >&2; exit 1; }
grep -Eq '"accessibility":(true|false)' <<<"$HEALTH_REPLY" || { echo "helper health missing accessibility boolean" >&2; exit 1; }
grep -Eq '"screenRecording":(true|false)' <<<"$HEALTH_REPLY" || { echo "helper health missing screenRecording boolean" >&2; exit 1; }

if command -v python3 >/dev/null 2>&1; then
  echo "==> Smoke testing bundled helper sidecar (socket mode)"
  python3 "$HELPER_PKG/scripts/smoke.py" --socket-only "$APP/Contents/MacOS/$SIDECAR_NAME" \
    || { echo "bundled helper socket smoke failed" >&2; exit 1; }
else
  echo "==> Skipping helper socket smoke (python3 not found)"
fi

echo "==> Staged $APP"
echo "Bundle id: $MAIN_ID; main: $EXE_NAME; helper sidecar: Contents/MacOS/$SIDECAR_NAME"
echo "Launch with: open \"$APP\""
echo "TCC note: the ad-hoc sidecar has its own cdhash; after rebuilding, check Accessibility, Screen Recording, Input Monitoring and Microphone in System Settings for both the app and helper as needed."
