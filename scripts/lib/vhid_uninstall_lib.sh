#!/bin/bash
# SPDX-License-Identifier: MIT
# vhid_uninstall_lib.sh — per-user goldendive residue cleanup for uninstall.
#
# Ported/adapted from Skypro v0.0.6 (155208f) scripts/uninstall_vhid.sh
# cleanup_user_residue(). Copyright (c) 2026 tu95 — MIT License; see
# LICENSES/Skypro-MIT.txt. Modifications Copyright (c) 2026 goldendive contributors.

# Clean per-user app residue using DROPPED privileges (sudo -H -u "$user") so root
# never follows user-controlled symlinks inside ~/Library. Best-effort only.
cleanup_user_residue() {
  local user="$1"
  [[ -n "$user" && "$user" != "root" && "$user" != "loginwindow" ]] || return 0
  id "$user" >/dev/null 2>&1 || return 0

  local home=""
  home="$(dscl . -read "/Users/${user}" NFSHomeDirectory 2>/dev/null | sed -n 's/^NFSHomeDirectory: //p' | head -n 1 || true)"
  if [[ -z "$home" || "$home" != /* ]]; then
    home="/Users/${user}"
  fi
  home="${home%/}"
  [[ -n "$home" && "$home" != "/" && -d "$home" && ! -L "$home" ]] || return 0

  local log_uuid=""
  log_uuid="$(sudo -H -u "$user" /usr/bin/defaults read com.goldendive.app GDLogDirUUID 2>/dev/null || true)"
  log_uuid="$(printf '%s' "$log_uuid" | tr -d '[:space:]"')"
  local pref_plist="${home}/Library/Preferences/com.goldendive.app.plist"
  if [[ -z "$log_uuid" && ! -L "${home}/Library" && ! -L "${home}/Library/Preferences" && -f "$pref_plist" && ! -L "$pref_plist" ]]; then
    log_uuid="$(sudo -H -u "$user" /usr/libexec/PlistBuddy -c 'Print :GDLogDirUUID' "$pref_plist" 2>/dev/null || true)"
    log_uuid="$(printf '%s' "$log_uuid" | tr -d '[:space:]"')"
  fi

  # Only accept a safe UUID-shaped directory component (no slashes / traversal) and refuse symlinks.
  if [[ "$log_uuid" =~ ^[A-Za-z0-9-]{16,64}$ ]]; then
    local log_dir="${home}/Library/Logs/${log_uuid}"
    if [[ ! -L "${home}/Library" && ! -L "${home}/Library/Logs" && -d "$log_dir" && ! -L "$log_dir" ]]; then
      sudo -H -u "$user" /bin/rm -rf -- "$log_dir" 2>/dev/null || true
      echo "Removed per-user goldendive log directory for ${user}."
    fi
  fi

  if sudo -H -u "$user" /usr/bin/defaults delete com.goldendive.app >/dev/null 2>&1; then
    echo "Removed per-user com.goldendive.app preferences for ${user}."
  elif [[ ! -L "${home}/Library" && ! -L "${home}/Library/Preferences" && -f "$pref_plist" && ! -L "$pref_plist" ]]; then
    sudo -H -u "$user" /bin/rm -f -- "$pref_plist" 2>/dev/null || true
  fi
}
