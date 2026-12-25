#!/bin/bash
# SPDX-License-Identifier: MIT
# vhid_status.sh — Non-root, read-only inspection of goldendive Virtual HID
# readiness. Never invokes sudo and never modifies the system.
#
# Ported/adapted from Skypro v0.0.6 (155208f) scripts/uninstall_vhid.sh
# manifest inspection patterns. Copyright (c) 2026 tu95 — MIT License; see
# LICENSES/Skypro-MIT.txt. Modifications Copyright (c) 2026 goldendive contributors.
#
# Usage: scripts/vhid_status.sh [--require-ready]
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=lib/vhid_common.sh
source "$DIR/lib/vhid_common.sh"

REQUIRE_READY=0
for arg in "$@"; do
  case "$arg" in
    --require-ready) REQUIRE_READY=1 ;;
    -h|--help)
      echo "Usage: $0 [--require-ready]"
      echo "Read-only status for goldendive's GoldendiveHIDBridge and Karabiner v9 driver."
      exit 0
      ;;
    *) echo "ERROR: unknown option: $arg" >&2; exit 1 ;;
  esac
done

MISSING=()
note_missing() { MISSING+=("$1"); }

echo "== goldendive Virtual HID status (read-only, no sudo) =="

if [[ -f "$VHID_MANIFEST_PLIST" && ! -L "$VHID_MANIFEST_PLIST" ]]; then
  echo "manifest: $VHID_MANIFEST_PLIST"
  SUPPORT_DIR="$(read_pref SDInstallSupportDir)"
  LOG_DIR="$(read_pref SDInstallLogDir)"
  EP_FILE="$(read_pref SDInstallEndpointFile)"
  TOKEN_FILE="$(read_pref SDInstallTokenFile)"
  BPLIST="$(read_pref SDInstallBridgePlist)"
  BRIDGE_LABEL="$(read_pref SDInstallBridgeLabel)"
  KPLIST="$(read_pref SDInstallKarabinerPlist)"
  PKG_INSTALLED="$(read_pref SDInstallKarabinerPkgInstalled)"
  echo "  support_dir: $SUPPORT_DIR"
  echo "  log_dir: $LOG_DIR"
  echo "  endpoint: $EP_FILE"
  echo "  token_file: ${TOKEN_FILE:-not recorded}"
  echo "  bridge_plist: $BPLIST"
  echo "  karabiner_plist: $KPLIST"
  echo "  karabiner_pkg_installed: ${PKG_INSTALLED:-unknown}"
else
  echo "manifest: not found ($VHID_MANIFEST_PLIST)"
  if [[ -L "$VHID_MANIFEST_PLIST" ]]; then
    echo "  WARNING: manifest path is a symlink; refusing to trust it."
  fi
  SUPPORT_DIR=""; LOG_DIR=""; EP_FILE=""; TOKEN_FILE=""; BPLIST=""; BRIDGE_LABEL=""; KPLIST=""; PKG_INSTALLED=""
  note_missing "manifest"
fi

if [[ -n "${BPLIST:-}" ]]; then
  if is_valid_uuid_plist "$BPLIST" && [[ -f "$BPLIST" && ! -L "$BPLIST" ]]; then
    echo "bridge LaunchDaemon plist: present ($(stat -f '%Sp %Su:%Sg' "$BPLIST" 2>/dev/null || echo '?'))"
  else
    echo "bridge LaunchDaemon plist: MISSING or invalid ($BPLIST)"
    note_missing "bridge_plist"
  fi
fi

# The installed bridge binary is UUID-named, so pgrep -x by product name cannot find it.
# Prefer the manifest-recorded LaunchDaemon label; fall back to processes under support dir.
BRIDGE_PIDS=""
if [[ -n "${BRIDGE_LABEL:-}" ]] && launchctl print "system/${BRIDGE_LABEL}" >/dev/null 2>&1; then
  BRIDGE_PIDS="$(launchctl print "system/${BRIDGE_LABEL}" 2>/dev/null | awk '/^[[:space:]]*pid = / {print $3; exit}')"
fi
if [[ -z "$BRIDGE_PIDS" && -n "${SUPPORT_DIR:-}" ]]; then
  BRIDGE_PIDS="$(pgrep -f -- "${SUPPORT_DIR}/" 2>/dev/null | tr '\n' ' ' || true)"
fi
if [[ -n "$BRIDGE_PIDS" ]]; then
  echo "bridge process: running (pid ${BRIDGE_PIDS% })"
else
  echo "bridge process: not running"
  note_missing "bridge_process"
fi

if [[ -n "${EP_FILE:-}" ]]; then
  if is_valid_uuid_endpoint_file "$EP_FILE" && [[ -f "$EP_FILE" && ! -L "$EP_FILE" ]]; then
    SOCK_PATH="$(tr -d '\r\n' < "$EP_FILE" 2>/dev/null || true)"
    if is_valid_bridge_sock_path "$SOCK_PATH" && [[ -S "$SOCK_PATH" && ! -L "$SOCK_PATH" ]]; then
      echo "bridge socket: $SOCK_PATH ($(stat -f '%Sp %Su:%Sg' "$SOCK_PATH" 2>/dev/null || echo '?'))"
    else
      echo "bridge socket: MISSING or invalid (endpoint content: '${SOCK_PATH}')"
      note_missing "bridge_socket"
    fi
  else
    echo "endpoint file: MISSING or invalid ($EP_FILE)"
    note_missing "endpoint_file"
  fi
else
  note_missing "endpoint_file"
fi

if [[ -n "${TOKEN_FILE:-}" ]]; then
  TOKEN_DIR="$(dirname "$TOKEN_FILE")"
  if is_valid_uuid_endpoint_file "$TOKEN_FILE" && [[ "$TOKEN_DIR" == "${SUPPORT_DIR:-}" && -f "$TOKEN_FILE" && ! -L "$TOKEN_FILE" ]]; then
    TOKEN_MODE="$(stat -f '%Sp' "$TOKEN_FILE" 2>/dev/null || echo '?')"
    if [[ "$TOKEN_MODE" == "-rw-------" ]]; then
      echo "auth token file: present (0600, $(stat -f '%Su:%Sg' "$TOKEN_FILE" 2>/dev/null || echo '?'))"
    else
      echo "auth token file: WEAK PERMISSIONS ($TOKEN_MODE; expected 0600)"
      note_missing "auth_token_permissions"
    fi
  else
    echo "auth token file: MISSING or invalid ($TOKEN_FILE)"
    note_missing "auth_token_file"
  fi
else
  note_missing "auth_token_file"
fi

if [[ -n "${SUPPORT_DIR:-}" ]]; then
  if is_valid_uuid_support_dir "$SUPPORT_DIR" && [[ -d "$SUPPORT_DIR" && ! -L "$SUPPORT_DIR" ]]; then
    echo "support dir: present ($(stat -f '%Sp %Su:%Sg' "$SUPPORT_DIR" 2>/dev/null || echo '?'))"
  else
    echo "support dir: MISSING or invalid ($SUPPORT_DIR)"
    note_missing "support_dir"
  fi
fi

KARABINER_PIDS="$(pgrep -f "Karabiner-VirtualHIDDevice-Daemon" 2>/dev/null | tr '\n' ' ' || true)"
if [[ -n "$KARABINER_PIDS" ]]; then
  echo "karabiner daemon: running (pid ${KARABINER_PIDS% })"
else
  echo "karabiner daemon: not running"
  note_missing "karabiner_daemon"
fi
if [[ -x "$VHID_KARABINER_DAEMON" ]]; then
  echo "karabiner daemon binary: present"
else
  echo "karabiner daemon binary: not installed ($VHID_KARABINER_DAEMON)"
  note_missing "karabiner_daemon_binary"
fi
if [[ -d "/Applications/.Karabiner-VirtualHIDDevice-Manager.app" ]]; then
  echo "karabiner manager app: present"
else
  echo "karabiner manager app: not installed"
  note_missing "karabiner_manager"
fi

if command -v systemextensionsctl >/dev/null 2>&1; then
  EXT_LINES="$(systemextensionsctl list 2>/dev/null | grep -i 'Karabiner-DriverKit-VirtualHIDDevice' | head -n 2 || true)"
  if [[ -n "$EXT_LINES" ]]; then
    echo "system extension:"
    printf '%s\n' "$EXT_LINES" | sed 's/^/  /'
  else
    echo "system extension: not listed (enable in System Settings > Login Items & Extensions)"
    note_missing "driver_extension"
  fi
fi

if [[ -n "${LOG_DIR:-}" ]] && is_valid_uuid_log_dir "$LOG_DIR" && [[ -d "$LOG_DIR" && ! -L "$LOG_DIR" ]]; then
  echo "bridge logs: $LOG_DIR"
  if [[ -r "$LOG_DIR" ]]; then
    ls -1t "$LOG_DIR"/*.log 2>/dev/null | head -n 5 | sed 's/^/  /' || true
    latest="$(ls -1t "$LOG_DIR"/*.log 2>/dev/null | head -n 1 || true)"
    if [[ -n "$latest" && -r "$latest" ]]; then
      echo "  --- tail: $(basename "$latest") ---"
      tail -n 20 "$latest" | sed 's/^/  /'
    fi
  else
    echo "  (root-owned 0700 log dir; run 'sudo tail -n 50 \"$LOG_DIR\"/*.log' to inspect driver readiness lines)"
  fi
else
  echo "bridge logs: not available"
  note_missing "bridge_logs"
fi

echo
if [[ "${#MISSING[@]}" -eq 0 ]]; then
  echo "RESULT: READY (bridge, socket, and Karabiner daemon are present)"
  exit 0
fi
echo "RESULT: NOT READY (missing: ${MISSING[*]})"
echo "Owner steps: see scripts/README-vhid.md (sudo install, extension approval, TCC/T1-T8)."
if [[ "$REQUIRE_READY" -eq 1 ]]; then
  exit 1
fi
exit 0
