#!/bin/bash
# SPDX-License-Identifier: MIT
# install_vhid.sh — One-click installer for goldendive's Kernel Virtual HID
# (Karabiner DriverKit v9.0.0 + root GoldendiveHIDBridge).
#
# Every installed system path (support dir, bridge binary, logs, LaunchDaemon
# labels & plists) is UUID-randomized at install time so zero static paths exist
# outside the goldendive app bundle.
#
# Ported/adapted from Skypro v0.0.6 (155208f) scripts/install_vhid.sh.
# Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
# Modifications Copyright (c) 2026 goldendive contributors.
#
# Usage: sudo ./scripts/install_vhid.sh [--skip-activate] [--reinstall-driver] [local .pkg path]
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$DIR/.." && pwd)"
# shellcheck source=lib/vhid_common.sh
source "$DIR/lib/vhid_common.sh"
# shellcheck source=lib/vhid_pkg.sh
source "$DIR/lib/vhid_pkg.sh"
# shellcheck source=lib/vhid_cleanup.sh
source "$DIR/lib/vhid_cleanup.sh"
# shellcheck source=lib/vhid_launchd.sh
source "$DIR/lib/vhid_launchd.sh"

SKIP_ACTIVATE=0
REINSTALL_DRIVER=0
PKG_ARG=""

usage() {
  cat <<EOF
Usage: sudo $0 [--skip-activate] [--reinstall-driver] [local .pkg path]
  --skip-activate     Do not request DriverKit extension activation now.
  --reinstall-driver  Reinstall the verified Karabiner v${VHID_PKG_VER} package even if present.
  local .pkg path     Optional local Karabiner package; downloaded and verified otherwise.
EOF
}

for arg in "$@"; do
  case "$arg" in
    --skip-activate) SKIP_ACTIVATE=1 ;;
    --reinstall-driver) REINSTALL_DRIVER=1 ;;
    -h|--help) usage; exit 0 ;;
    --*) echo "ERROR: unknown option: $arg" >&2; usage >&2; exit 1 ;;
    *)
      if [[ -z "$PKG_ARG" ]]; then
        PKG_ARG="$arg"
      else
        echo "ERROR: unexpected extra argument: $arg" >&2
        exit 1
      fi
      ;;
  esac
done

if [[ "$(id -u)" -ne 0 ]]; then
  echo "Please run with sudo: sudo $0" >&2
  exit 1
fi

TMP_STAGE_DIR=""
KARABINER_PKG_INSTALLED=0
PREV_KARABINER_PKG_INSTALLED=0
NEED_KARABINER_PKG=0
PKG_STAGED=""
BRIDGE_SRC=""
SUPPORT_DIR=""
LOG_DIR=""
KPLIST=""
BPLIST=""
SUPPORT_DIR_CREATED=0
LOG_DIR_CREATED=0
KPLIST_CREATED=0
BPLIST_CREATED=0
MANIFEST_UUID_WRITTEN=0

cleanup_tmp() {
  if [[ -n "${TMP_STAGE_DIR:-}" && -d "${TMP_STAGE_DIR:-}" ]]; then
    rm -rf -- "$TMP_STAGE_DIR" || true
  fi
}

# Clean up only paths created by this run if it fails before the final manifest records them.
cleanup_failed_install() {
  local rc="$1"
  [[ "$rc" -ne 0 ]] || return 0
  [[ "$MANIFEST_UUID_WRITTEN" -eq 0 ]] || return 0
  if [[ "$BPLIST_CREATED" -eq 1 && -n "$BPLIST" ]]; then
    launchctl bootout system "$BPLIST" 2>/dev/null || true
    rm -f -- "$BPLIST" || true
  fi
  if [[ "$KPLIST_CREATED" -eq 1 && -n "$KPLIST" ]]; then
    launchctl bootout system "$KPLIST" 2>/dev/null || true
    rm -f -- "$KPLIST" || true
  fi
  if [[ "$LOG_DIR_CREATED" -eq 1 && -n "$LOG_DIR" ]]; then
    rm -rf -- "$LOG_DIR" || true
  fi
  if [[ "$SUPPORT_DIR_CREATED" -eq 1 && -n "$SUPPORT_DIR" ]]; then
    rm -rf -- "$SUPPORT_DIR" || true
  fi
}

cleanup_on_exit() {
  local rc=$?
  trap - EXIT
  cleanup_tmp
  cleanup_failed_install "$rc" || true
  exit "$rc"
}
trap cleanup_on_exit EXIT

# Resolve GoldendiveHIDBridge BEFORE touching any previous working installation.
if ! BRIDGE_SRC="$(find_bridge_binary "$DIR" "$ROOT")"; then
  echo "ERROR: GoldendiveHIDBridge executable not found." >&2
  echo "       Build it first with scripts/build_vhid.sh (run scripts/package-local.sh first" >&2
  echo "       if you want it staged inside dist/local/Goldendive.app)." >&2
  exit 1
fi

# Resolve, stage into a root-only 0700 temp directory (eliminating TOCTOU between
# verification and installer), and cryptographically verify the Karabiner package
# BEFORE removing any previous goldendive installation.
if [[ "$REINSTALL_DRIVER" -eq 1 || ! -x "$VHID_KARABINER_DAEMON" || ! -x "$VHID_KARABINER_MGR" ]]; then
  NEED_KARABINER_PKG=1
  TMP_STAGE_DIR="$(mktemp -d /tmp/goldendive-vhid.XXXXXX)"
  chown root:wheel "$TMP_STAGE_DIR"
  chmod 700 "$TMP_STAGE_DIR"
  PKG_STAGED="${TMP_STAGE_DIR}/${VHID_PKG_NAME}"
  stage_karabiner_pkg "$DIR" "$PKG_ARG" "$PKG_STAGED"
fi

cleanup_previous_install

# If a previous goldendive installation owned the Karabiner package, persist ownership
# immediately so a mid-install failure cannot lose the ownership flag.
if [[ "$PREV_KARABINER_PKG_INSTALLED" -eq 1 ]]; then
  write_pkg_ownership_manifest
fi

# Resolve the console GUI user once: used for extension activation and --allow-uid.
CONSOLE_UID="$(resolve_console_uid)"

# Generate fresh per-installation UUIDs for every root path.
SUPPORT_UUID="$(new_uuid)"
BIN_UUID="$(new_uuid)"
EP_UUID="$(new_uuid)"
TOKEN_UUID="$(new_uuid)"
LOG_DIR_UUID="$(new_uuid)"
BRIDGE_LOG_UUID="$(new_uuid)"
BRIDGE_OUT_UUID="$(new_uuid)"
BRIDGE_ERR_UUID="$(new_uuid)"
KARABINER_OUT_UUID="$(new_uuid)"
KARABINER_ERR_UUID="$(new_uuid)"
BRIDGE_LABEL="com.local.$(new_uuid)"
KARABINER_LABEL="com.local.$(new_uuid)"

SUPPORT_DIR="/Library/Application Support/${SUPPORT_UUID}"
BRIDGE_DST="${SUPPORT_DIR}/${BIN_UUID}"
EP_FILE="${SUPPORT_DIR}/.${EP_UUID}"
TOKEN_FILE="${SUPPORT_DIR}/.${TOKEN_UUID}"
# Place the production bridge socket inside root-owned SUPPORT_DIR (72 bytes < 104 sun_path max)
# so non-root users cannot pre-create or squat on the socket path in /tmp.
BRIDGE_SOCK="${SUPPORT_DIR}/b.sock"
LOG_DIR="/Library/Logs/${LOG_DIR_UUID}"
BRIDGE_LOG="${LOG_DIR}/${BRIDGE_LOG_UUID}.log"
BRIDGE_OUT="${LOG_DIR}/${BRIDGE_OUT_UUID}.log"
BRIDGE_ERR="${LOG_DIR}/${BRIDGE_ERR_UUID}.log"
KARABINER_OUT="${LOG_DIR}/${KARABINER_OUT_UUID}.log"
KARABINER_ERR="${LOG_DIR}/${KARABINER_ERR_UUID}.log"
KPLIST="/Library/LaunchDaemons/${KARABINER_LABEL}.plist"
BPLIST="/Library/LaunchDaemons/${BRIDGE_LABEL}.plist"

SUPPORT_DIR_CREATED=1
LOG_DIR_CREATED=1
mkdir -p "$SUPPORT_DIR" "$LOG_DIR"
chown root:wheel "$SUPPORT_DIR" "$LOG_DIR"
chmod 755 "$SUPPORT_DIR"
chmod 700 "$LOG_DIR"

# Per-install request token for the root bridge (mode 0600; readable by the allowed GUI uid).
# Request-level token auth + audit is required in addition to same-UID peer checks.
TOKEN_HEX="$(/usr/bin/od -An -N32 -tx1 /dev/urandom | /usr/bin/tr -d ' \n')"
if [[ ! "$TOKEN_HEX" =~ ^[0-9a-f]{64}$ ]]; then
  echo "ERROR: failed to generate bridge auth token" >&2
  exit 1
fi
( umask 077; printf '%s\n' "$TOKEN_HEX" > "$TOKEN_FILE" )
unset TOKEN_HEX
chmod 600 "$TOKEN_FILE"
if [[ -n "$CONSOLE_UID" ]]; then
  chown "${CONSOLE_UID}" "$TOKEN_FILE"
else
  chown root:wheel "$TOKEN_FILE"
fi

echo "=== [1/4] Checking/installing Karabiner-DriverKit-VirtualHIDDevice v${VHID_PKG_VER} ==="
KARABINER_PKG_INSTALLED=0
if [[ "$NEED_KARABINER_PKG" -eq 1 ]]; then
  echo "Installing verified Karabiner DriverKit package..."
  installer -pkg "$PKG_STAGED" -target /
  KARABINER_PKG_INSTALLED=1
  write_pkg_ownership_manifest
else
  if [[ "$PREV_KARABINER_PKG_INSTALLED" -eq 1 ]]; then
    KARABINER_PKG_INSTALLED=1
  fi
  echo "Karabiner VirtualHIDDevice already installed; skipping .pkg."
fi

echo "=== [2/4] DriverKit system extension activation ==="
if [[ "$SKIP_ACTIVATE" -eq 0 ]]; then
  echo "Requesting DriverKit system extension activation..."
  if [[ -n "$CONSOLE_UID" ]]; then
    launchctl asuser "$CONSOLE_UID" "$VHID_KARABINER_MGR" activate 2>/dev/null || "$VHID_KARABINER_MGR" activate || true
  else
    "$VHID_KARABINER_MGR" activate || true
  fi
else
  echo "--skip-activate specified; activation will be triggered from goldendive GUI session."
fi

echo "=== [3/4] Installing UUID-randomized Karabiner Daemon LaunchDaemon ==="
# If a standalone Karabiner-Elements LaunchDaemon is already active and we did not install
# the package, reuse it rather than spawning a competing second KeepAlive daemon.
EXISTING_PQRS_DAEMON=0
if [[ "$NEED_KARABINER_PKG" -eq 0 && "$PREV_KARABINER_PKG_INSTALLED" -eq 0 ]]; then
  if launchctl print "system/${VHID_KARABINER_STANDALONE_LABEL}" >/dev/null 2>&1; then
    EXISTING_PQRS_DAEMON=1
  fi
fi

if [[ "$EXISTING_PQRS_DAEMON" -eq 1 ]]; then
  echo "Standalone Karabiner VirtualHID daemon already managed by org.pqrs; reusing it."
  KARABINER_LABEL=""
  KPLIST=""
else
  KPLIST_CREATED=1
  write_karabiner_daemon_plist "$KPLIST" "$KARABINER_LABEL" "$KARABINER_OUT" "$KARABINER_ERR"
  launchctl bootout system "$KPLIST" 2>/dev/null || true
  launchctl bootstrap system "$KPLIST"
  launchctl kickstart -k "system/${KARABINER_LABEL}" || true
fi

echo "=== [4/4] Installing UUID-randomized HID Bridge LaunchDaemon ==="
cp -- "$BRIDGE_SRC" "$BRIDGE_DST"
chown root:wheel "$BRIDGE_DST"
chmod 755 "$BRIDGE_DST"

# Only the console GUI user may connect to the bridge socket (root peer is rejected otherwise).
if [[ -n "$CONSOLE_UID" ]]; then
  ALLOW_UID_MSG="allowed uid ${CONSOLE_UID}"
else
  ALLOW_UID_MSG="no console uid; bridge falls back to /dev/console owner"
  echo "Warning: could not determine console user; omitting --allow-uid." >&2
fi

BPLIST_CREATED=1
write_bridge_daemon_plist "$BPLIST" "$BRIDGE_LABEL" "$BRIDGE_DST" "$BRIDGE_SOCK" \
  "$TOKEN_FILE" "$EP_FILE" "$BRIDGE_LOG" "$BRIDGE_OUT" "$BRIDGE_ERR" "$CONSOLE_UID"
write_install_manifest "$SUPPORT_DIR" "$LOG_DIR" "$EP_FILE" "$TOKEN_FILE" "$BRIDGE_LABEL" "$BPLIST" \
  "$KARABINER_LABEL" "$KPLIST" "$KARABINER_PKG_INSTALLED"
MANIFEST_UUID_WRITTEN=1

launchctl bootout system "$BPLIST" 2>/dev/null || true
launchctl bootstrap system "$BPLIST"
launchctl kickstart -k "system/${BRIDGE_LABEL}" || true

sleep 1
echo "=== UUID-isolated installation complete (${ALLOW_UID_MSG}) ==="
if [[ -f "$EP_FILE" ]]; then
  echo "Active randomized bridge socket: $(cat "$EP_FILE")"
fi
