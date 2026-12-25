#!/bin/bash
# SPDX-License-Identifier: MIT
# vhid_common.sh — shared constants, manifest helpers, and path validators for
# goldendive's Virtual HID installer/uninstaller/status scripts.
#
# Ported/adapted from Skypro v0.0.6 (155208f) scripts/install_vhid.sh and
# scripts/uninstall_vhid.sh. Copyright (c) 2026 tu95 — MIT License; see
# LICENSES/Skypro-MIT.txt. Modifications Copyright (c) 2026 goldendive contributors.
#
# Source this file; it must not perform any side effects.

VHID_PKG_VER="9.0.0"
VHID_PKG_NAME="Karabiner-DriverKit-VirtualHIDDevice-${VHID_PKG_VER}.pkg"
VHID_PKG_URL="https://github.com/pqrs-org/Karabiner-DriverKit-VirtualHIDDevice/raw/main/dist/${VHID_PKG_NAME}"
# Pinned integrity + signing identity for Karabiner-DriverKit-VirtualHIDDevice v9.0.0.
# The download URL above is mutable; this SHA-256 and the Developer ID Installer team check in
# verify_karabiner_pkg() are the security boundary. When upgrading VHID_PKG_VER, update BOTH
# constants together after verifying the new notarized package with shasum + pkgutil --check-signature.
VHID_PKG_SHA256="854caad5ccd5bbcd06614bb7421b2202f328816cc3a14cb0a7fbb80c680fcc24"
VHID_KARABINER_TEAM_ID="G43BCU2T37"
VHID_KARABINER_DAEMON="/Library/Application Support/org.pqrs/Karabiner-DriverKit-VirtualHIDDevice/Applications/Karabiner-VirtualHIDDevice-Daemon.app/Contents/MacOS/Karabiner-VirtualHIDDevice-Daemon"
VHID_KARABINER_MGR="/Applications/.Karabiner-VirtualHIDDevice-Manager.app/Contents/MacOS/Karabiner-VirtualHIDDevice-Manager"
VHID_KARABINER_STANDALONE_LABEL="org.pqrs.service.daemon.Karabiner-VirtualHIDDevice-Daemon"
VHID_MANIFEST_PLIST="/Library/Preferences/com.goldendive.app.plist"
VHID_PKG_CACHE_DIR="/Library/Caches/com.goldendive.app"
VHID_BRIDGE_NAME="GoldendiveHIDBridge"

new_uuid() {
  uuidgen | tr '[:upper:]' '[:lower:]'
}

read_pref() {
  if [[ -f "$VHID_MANIFEST_PLIST" && ! -L "$VHID_MANIFEST_PLIST" ]]; then
    /usr/libexec/PlistBuddy -c "Print :$1" "$VHID_MANIFEST_PLIST" 2>/dev/null || true
  fi
}

is_truthy() {
  case "${1:-}" in
    true|TRUE|1|YES|yes) return 0 ;;
    *) return 1 ;;
  esac
}

# Atomically write a root-owned 0644 plist from stdin. Refuses to replace a symlink.
write_root_plist() {
  local dest="$1"
  local tmp
  if [[ -L "$dest" ]]; then
    echo "ERROR: refusing to write root plist through symlink: $dest" >&2
    return 1
  fi
  tmp="$(mktemp "${dest}.tmp.XXXXXX")" || return 1
  if ! cat > "$tmp"; then
    rm -f -- "$tmp"
    return 1
  fi
  if ! chown root:wheel "$tmp" || ! chmod 644 "$tmp" || ! mv -f -- "$tmp" "$dest"; then
    rm -f -- "$tmp"
    return 1
  fi
}

is_valid_uuid_plist() {
  local p="${1:-}"
  local re='^/Library/LaunchDaemons/com\.local\.[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\.plist$'
  [[ "$p" =~ $re ]]
}

is_valid_uuid_support_dir() {
  local p="${1:-}"
  local re='^/Library/Application Support/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
  [[ "$p" =~ $re ]]
}

is_valid_uuid_log_dir() {
  local p="${1:-}"
  local re='^/Library/Logs/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
  [[ "$p" =~ $re ]]
}

is_valid_uuid_endpoint_file() {
  local p="${1:-}"
  local re='^/Library/Application Support/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/\.[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
  [[ "$p" =~ $re ]]
}

# Strictly validate endpoint file content: accepts root-owned SUPPORT_DIR/b.sock or /tmp/.<uuidv4>.sock.
is_valid_bridge_sock_path() {
  local p="${1:-}"
  local re_tmp='^/tmp/\.[0123456789abcdef]{8}-[0123456789abcdef]{4}-4[0123456789abcdef]{3}-[89ab][0123456789abcdef]{3}-[0123456789abcdef]{12}\.sock$'
  local re_sup='^/Library/Application Support/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/b\.sock$'
  [[ "$p" =~ $re_tmp || "$p" =~ $re_sup ]]
}

# Resolve the console GUI user's uid (or SUDO_UID fallback). Prints empty when unknown.
resolve_console_uid() {
  local user uid=""
  user="$(stat -f%Su /dev/console 2>/dev/null || true)"
  if [[ -n "$user" && "$user" != "root" && "$user" != "loginwindow" ]]; then
    uid="$(id -u "$user" 2>/dev/null || true)"
  fi
  if [[ -z "$uid" && -n "${SUDO_UID:-}" && "${SUDO_UID:-0}" != "0" ]]; then
    uid="$SUDO_UID"
  fi
  if [[ -n "$uid" && ! "$uid" =~ ^[0-9]+$ ]]; then
    uid=""
  fi
  printf '%s\n' "$uid"
}

# Locate a real (non-symlink) executable GoldendiveHIDBridge. Prints its path.
find_bridge_binary() {
  local dir="${1:-}" root="${2:-}"
  local cands=()
  [[ -n "$root" ]] && cands+=("$root/dist/local/Goldendive.app/Contents/MacOS/${VHID_BRIDGE_NAME}")
  cands+=(
    "$dir/../dist/local/Goldendive.app/Contents/MacOS/${VHID_BRIDGE_NAME}"
  )
  if [[ "${VHID_BRIDGE_INCLUDE_SYSTEM:-1}" == "1" ]]; then
    cands+=("/Applications/Goldendive.app/Contents/MacOS/${VHID_BRIDGE_NAME}")
  fi
  cands+=(
    "$dir/../${VHID_BRIDGE_NAME}"
    "$dir/${VHID_BRIDGE_NAME}"
    "$dir/../MacOS/${VHID_BRIDGE_NAME}"
    "$dir/../Goldendive.app/Contents/MacOS/${VHID_BRIDGE_NAME}"
  )
  local cand
  for cand in "${cands[@]}"; do
    if [[ -n "$cand" && -x "$cand" && -f "$cand" && ! -L "$cand" ]]; then
      printf '%s\n' "$cand"
      return 0
    fi
  done
  return 1
}

# Request DriverKit extension activation without hanging forever when macOS
# reports the extension is waiting for user approval or a reboot.
activate_karabiner_bounded() {
  local console_uid="${1:-}" timeout_s="${2:-20}"
  local mgr="$VHID_KARABINER_MGR"
  local modes=(direct)
  [[ -n "$console_uid" ]] && modes=(asuser direct)
  local mode pid waited rc
  for mode in "${modes[@]}"; do
    if [[ "$mode" == "asuser" ]]; then
      launchctl asuser "$console_uid" "$mgr" activate 2>/dev/null &
    else
      "$mgr" activate 2>/dev/null &
    fi
    pid=$!
    waited=0
    while kill -0 "$pid" 2>/dev/null && [[ "$waited" -lt "$timeout_s" ]]; do
      sleep 1
      waited=$((waited + 1))
    done
    if kill -0 "$pid" 2>/dev/null; then
      echo "Warning: DriverKit extension activation still waiting for approval/reboot after ${timeout_s}s; continuing." >&2
      kill "$pid" 2>/dev/null || true
      pkill -f -- "$mgr activate" 2>/dev/null || true
      wait "$pid" 2>/dev/null || true
      return 124
    fi
    wait "$pid" 2>/dev/null
    rc=$?
    if [[ "$rc" -eq 0 ]]; then return 0; fi
  done
  return 1
}
