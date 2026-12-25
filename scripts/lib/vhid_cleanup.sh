#!/bin/bash
# SPDX-License-Identifier: MIT
# vhid_cleanup.sh — remove only a previous goldendive UUID-isolated install.
#
# Ported/adapted from Skypro v0.0.6 (155208f) scripts/install_vhid.sh
# cleanup_previous(). Copyright (c) 2026 tu95 — MIT License; see
# LICENSES/Skypro-MIT.txt. Modifications Copyright (c) 2026 goldendive contributors.
#
# Deliberately never touches Skypro, SkyDriver, or unrelated Karabiner paths.

# Reads the manifest, sets PREV_KARABINER_PKG_INSTALLED, and removes previous
# goldendive UUID LaunchDaemons/support/log dirs/socket/manifest.
cleanup_previous_install() {
  PREV_KARABINER_PKG_INSTALLED=0
  local prev_kpkg
  prev_kpkg="$(read_pref SDInstallKarabinerPkgInstalled)"
  if is_truthy "$prev_kpkg"; then
    PREV_KARABINER_PKG_INSTALLED=1
  fi

  local old_bplist old_kplist old_support old_log old_ep
  old_bplist="$(read_pref SDInstallBridgePlist)"
  old_kplist="$(read_pref SDInstallKarabinerPlist)"
  old_support="$(read_pref SDInstallSupportDir)"
  old_log="$(read_pref SDInstallLogDir)"
  old_ep="$(read_pref SDInstallEndpointFile)"

  local pl
  for pl in "$old_bplist" "$old_kplist"; do
    if is_valid_uuid_plist "$pl" && [[ -f "$pl" && ! -L "$pl" ]]; then
      launchctl bootout system "$pl" 2>/dev/null || true
      rm -f -- "$pl"
    fi
  done

  if is_valid_uuid_endpoint_file "$old_ep" && [[ -f "$old_ep" && ! -L "$old_ep" ]]; then
    local old_sock
    old_sock="$(tr -d '[:space:]' < "$old_ep" 2>/dev/null || true)"
    if is_valid_bridge_sock_path "$old_sock" && [[ -S "$old_sock" && ! -L "$old_sock" ]]; then
      rm -f -- "$old_sock" 2>/dev/null || true
    fi
  fi
  if is_valid_uuid_support_dir "$old_support" && [[ -d "$old_support" && ! -L "$old_support" ]]; then
    pkill -f -- "$old_support" 2>/dev/null || true
    rm -rf -- "$old_support"
  fi
  # Never kill the shared Karabiner daemon by name: an unrelated kernel-Elements
  # installation may own it. Our own UUID LaunchDaemon was stopped above.
  pkill -x "$VHID_BRIDGE_NAME" 2>/dev/null || true
  if is_valid_uuid_log_dir "$old_log" && [[ -d "$old_log" && ! -L "$old_log" ]]; then
    rm -rf -- "$old_log"
  fi
  rm -f -- "$VHID_MANIFEST_PLIST"
}
