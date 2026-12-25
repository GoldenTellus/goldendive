#!/bin/bash
# SPDX-License-Identifier: MIT
# uninstall_vhid.sh — Complete uninstaller for goldendive's Kernel Virtual HID &
# UUID LaunchDaemons. Removes only goldendive UUID artifacts; forgets the
# Karabiner package receipt only when goldendive installed it.
#
# Ported/adapted from Skypro v0.0.6 (155208f) scripts/uninstall_vhid.sh.
# Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
# Modifications Copyright (c) 2026 goldendive contributors.
#
# Usage: sudo ./scripts/uninstall_vhid.sh [--skip-deactivate] [--driver-only]
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=lib/vhid_common.sh
source "$DIR/lib/vhid_common.sh"
# shellcheck source=lib/vhid_uninstall_lib.sh
source "$DIR/lib/vhid_uninstall_lib.sh"

SKIP_DEACTIVATE=0
DRIVER_ONLY=0

usage() {
  cat <<EOF
Usage: sudo $0 [--skip-deactivate] [--driver-only]
  --skip-deactivate  Do not deactivate the DriverKit extension even if owned.
  --driver-only      Keep per-user goldendive app logs & preferences (in-app uninstall).
EOF
}

for arg in "$@"; do
  case "$arg" in
    --skip-deactivate) SKIP_DEACTIVATE=1 ;;
    --driver-only) DRIVER_ONLY=1 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "ERROR: unknown option: $arg" >&2; usage >&2; exit 1 ;;
  esac
done

if [[ "$(id -u)" -ne 0 ]]; then
  echo "Please run with sudo: sudo $0" >&2
  exit 1
fi

# Read the install manifest once; keep $VHID_MANIFEST_PLIST intact until Step 5
# succeeds so a partial failure never loses Karabiner package ownership tracking.
UUID_BPLIST="$(read_pref SDInstallBridgePlist)"
UUID_KPLIST="$(read_pref SDInstallKarabinerPlist)"
UUID_SUPPORT="$(read_pref SDInstallSupportDir)"
UUID_LOG="$(read_pref SDInstallLogDir)"
UUID_EP="$(read_pref SDInstallEndpointFile)"
UUID_KARABINER_PKG_INSTALLED="$(read_pref SDInstallKarabinerPkgInstalled)"

echo "=== [1/5] Deactivating Karabiner DriverKit system extension ==="
if ! is_truthy "$UUID_KARABINER_PKG_INSTALLED"; then
  echo "Karabiner driver package was not installed by goldendive; leaving any existing extension untouched."
elif [[ "$SKIP_DEACTIVATE" -eq 0 && -x "$VHID_KARABINER_MGR" ]]; then
  CONSOLE_USER="$(stat -f%Su /dev/console 2>/dev/null || true)"
  if [[ -n "$CONSOLE_USER" && "$CONSOLE_USER" != "root" && "$CONSOLE_USER" != "loginwindow" ]]; then
    CONSOLE_UID="$(id -u "$CONSOLE_USER" 2>/dev/null || true)"
    if [[ -n "$CONSOLE_UID" ]]; then
      launchctl asuser "$CONSOLE_UID" "$VHID_KARABINER_MGR" deactivate 2>/dev/null || "$VHID_KARABINER_MGR" deactivate || true
    else
      "$VHID_KARABINER_MGR" deactivate || true
    fi
  else
    "$VHID_KARABINER_MGR" deactivate || true
  fi
  sleep 1
fi

echo "=== [2/5] Stopping and removing goldendive UUID LaunchDaemons ==="
for plist in "$UUID_BPLIST" "$UUID_KPLIST"; do
  if is_valid_uuid_plist "$plist" && [[ -f "$plist" && ! -L "$plist" ]]; then
    launchctl bootout system "$plist" 2>/dev/null || true
    rm -f -- "$plist"
  fi
done
pkill -x "$VHID_BRIDGE_NAME" 2>/dev/null || true
# Do NOT kill the shared Karabiner daemon by name here: an unrelated Karabiner
# installation may own that process. Our own UUID LaunchDaemon was stopped above.

echo "=== [3/5] Removing goldendive UUID support directories, randomized sockets, and logs ==="
if is_valid_uuid_endpoint_file "$UUID_EP" && [[ -f "$UUID_EP" && ! -L "$UUID_EP" ]]; then
  SOCK_PATH="$(tr -d '\r\n' < "$UUID_EP" 2>/dev/null || true)"
  if is_valid_bridge_sock_path "$SOCK_PATH" && [[ -S "$SOCK_PATH" && ! -L "$SOCK_PATH" ]]; then
    rm -f -- "$SOCK_PATH" 2>/dev/null || true
  fi
fi
if is_valid_uuid_support_dir "$UUID_SUPPORT" && [[ -d "$UUID_SUPPORT" && ! -L "$UUID_SUPPORT" ]]; then
  pkill -f -- "$UUID_SUPPORT" 2>/dev/null || true
  rm -rf -- "$UUID_SUPPORT"
fi
if is_valid_uuid_log_dir "$UUID_LOG" && [[ -d "$UUID_LOG" && ! -L "$UUID_LOG" ]]; then
  rm -rf -- "$UUID_LOG"
fi

echo "=== [4/5] Per-user app logs & preferences ==="
if [[ "$DRIVER_ONLY" -eq 1 ]]; then
  echo "--driver-only specified (in-app uninstall); keeping active goldendive app logs & preferences intact."
else
  CLEANED_USERS=" "
  for candidate_user in "${SUDO_USER:-}" "$(stat -f%Su /dev/console 2>/dev/null || true)"; do
    [[ -n "$candidate_user" && "$candidate_user" != "root" && "$candidate_user" != "loginwindow" ]] || continue
    case "$CLEANED_USERS" in
      *" ${candidate_user} "*) continue ;;
    esac
    CLEANED_USERS="${CLEANED_USERS}${candidate_user} "
    cleanup_user_residue "$candidate_user"
  done
fi

echo "=== [5/5] Removing Karabiner-DriverKit-VirtualHIDDevice files & receipt ==="
if is_truthy "$UUID_KARABINER_PKG_INSTALLED"; then
  KARABINER_UNINSTALL="/Library/Application Support/org.pqrs/Karabiner-DriverKit-VirtualHIDDevice/scripts/uninstall/remove_files.sh"
  cleanup_failed=0
  if [[ -x "$KARABINER_UNINSTALL" && ! -L "$KARABINER_UNINSTALL" ]] && ! "$KARABINER_UNINSTALL"; then
    echo "Karabiner file removal failed; continuing cleanup." >&2
    cleanup_failed=1
  fi
  rm -rf -- "/Applications/.Karabiner-VirtualHIDDevice-Manager.app"
  rm -rf -- "/Library/Application Support/org.pqrs/Karabiner-DriverKit-VirtualHIDDevice"

  # The vendor uninstaller may already have removed the receipt.
  receipt="org.pqrs.Karabiner-DriverKit-VirtualHIDDevice"
  if ! receipts="$(pkgutil --pkgs)"; then
    echo "Could not check installed package receipts." >&2
    cleanup_failed=1
  elif grep -Fxq "$receipt" <<< "$receipts" && ! pkgutil --forget "$receipt"; then
    echo "Could not forget package receipt: $receipt" >&2
    cleanup_failed=1
  fi

  if [[ "$cleanup_failed" -ne 0 ]]; then
    exit 1
  fi
  # Remove empty vendor directories left behind by the vendor uninstaller, but
  # never recursively delete anything (preserves any standalone Karabiner data).
  for d in "/Library/Application Support/org.pqrs/tmp/rootonly" \
           "/Library/Application Support/org.pqrs/tmp" \
           "/Library/Application Support/org.pqrs"; do
    if [[ -d "$d" && ! -L "$d" ]]; then
      rmdir "$d" 2>/dev/null || true
    fi
  done
  echo "Removed Karabiner-DriverKit-VirtualHIDDevice installed by goldendive."
else
  echo "Karabiner-DriverKit-VirtualHIDDevice was not installed by goldendive; leaving existing installation and receipt intact."
fi

# Remove manifest only after Step 5 succeeds so retries never lose ownership state.
rm -f -- "$VHID_MANIFEST_PLIST"
echo "=== goldendive Kernel Virtual HID & all UUID runtime files completely uninstalled ==="
