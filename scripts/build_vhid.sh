#!/bin/bash
# SPDX-License-Identifier: MIT
# build_vhid.sh — Build GoldendiveHIDBridge (arm64, macOS 14+) and stage it.
#
# Ported/adapted from Skypro v0.0.6 (155208f) build.sh bridge stanza.
# Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
# Modifications Copyright (c) 2026 goldendive contributors.
#
# Does not require Tauri, Rust, or the Swift helper. If
# dist/local/Goldendive.app exists (from scripts/package-local.sh), the bridge is
# staged into Contents/MacOS and ad-hoc signed; otherwise it is compiled only to
# dist/local/GoldendiveHIDBridge. Never installs the driver or modifies the system.
#
# Usage: scripts/build_vhid.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DIST="$ROOT/dist/local"
APP="$DIST/Goldendive.app"
FLAT_BIN="$DIST/GoldendiveHIDBridge"
APP_BIN="$APP/Contents/MacOS/GoldendiveHIDBridge"
BRIDGE_ID="com.goldendive.vhidbridge"
MAIN_ID="com.goldendive.app"

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  echo "Usage: $(basename "$0")"
  echo "Builds native/vhid-bridge and stages into dist/local/Goldendive.app when present."
  exit 0
elif [[ $# -gt 0 ]]; then
  echo "ERROR: unknown argument: $1" >&2
  exit 1
fi

mkdir -p "$DIST"
echo "==> Building GoldendiveHIDBridge (arm64 macOS 14+)"
make -C "$ROOT/native/vhid-bridge" BIN="$FLAT_BIN"

if [[ ! -x "$FLAT_BIN" ]]; then
  echo "ERROR: bridge binary missing after build: $FLAT_BIN" >&2
  exit 1
fi

if command -v lipo >/dev/null 2>&1; then
  archs="$(lipo -archs "$FLAT_BIN" 2>/dev/null || true)"
  if [[ -n "$archs" && "$archs" != *arm64* ]]; then
    echo "ERROR: unexpected bridge architecture: $archs (expected arm64)" >&2
    exit 1
  fi
fi

echo "==> Ad-hoc signing $FLAT_BIN"
codesign --force --sign - --identifier "$BRIDGE_ID" "$FLAT_BIN"

if [[ -d "$APP/Contents/MacOS" ]]; then
  echo "==> Staging into $APP"
  cp -- "$FLAT_BIN" "$APP_BIN"
  chmod 755 "$APP_BIN"
  codesign --force --sign - --identifier "$BRIDGE_ID" "$APP_BIN"
  # Adding a nested executable changes the bundle seal; re-sign the main app the
  # same way scripts/package-local.sh does, then verify the whole bundle.
  codesign --force --sign - --identifier "$MAIN_ID" "$APP"
  codesign --verify --deep --strict --verbose=2 "$APP"
  echo "==> Staged $APP_BIN"
else
  echo "==> App bundle not found at $APP; compiled only to $FLAT_BIN"
  echo "    Run scripts/package-local.sh, then re-run scripts/build_vhid.sh to stage into the app."
fi
