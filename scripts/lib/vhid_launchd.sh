#!/bin/bash
# SPDX-License-Identifier: MIT
# vhid_launchd.sh — root LaunchDaemon plist and manifest writers.
#
# Ported/adapted from Skypro v0.0.6 (155208f) scripts/install_vhid.sh.
# Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
# Modifications Copyright (c) 2026 goldendive contributors.
#
# Requires vhid_common.sh to be sourced first.

write_karabiner_daemon_plist() {
  local plist="$1" label="$2" out_log="$3" err_log="$4"
  write_root_plist "$plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>${label}</string>
    <key>ProgramArguments</key>
    <array>
        <string>${VHID_KARABINER_DAEMON}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>StandardOutPath</key>
    <string>${out_log}</string>
    <key>StandardErrorPath</key>
    <string>${err_log}</string>
</dict>
</plist>
EOF
}

write_bridge_daemon_plist() {
  local plist="$1" label="$2" bridge_dst="$3" bridge_sock="$4"
  local token_file="$5" ep_file="$6" bridge_log="$7" out_log="$8"
  local err_log="$9" allow_uid="${10:-}"
  local allow_uid_xml=""
  if [[ -n "$allow_uid" ]]; then
    allow_uid_xml="        <string>--allow-uid</string>
        <string>${allow_uid}</string>
"
  fi
  write_root_plist "$plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>${label}</string>
    <key>ProgramArguments</key>
    <array>
        <string>${bridge_dst}</string>
        <string>--bridge-sock</string>
        <string>${bridge_sock}</string>
        <string>--endpoint-file</string>
        <string>${ep_file}</string>
        <string>--auth-token-file</string>
        <string>${token_file}</string>
        <string>--log</string>
        <string>${bridge_log}</string>
${allow_uid_xml}    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>StandardOutPath</key>
    <string>${out_log}</string>
    <key>StandardErrorPath</key>
    <string>${err_log}</string>
</dict>
</plist>
EOF
}

# Persist ownership of the Karabiner package immediately (crash-safe across reinstall).
write_pkg_ownership_manifest() {
  write_root_plist "$VHID_MANIFEST_PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>SDInstallKarabinerPkgInstalled</key>
    <true/>
</dict>
</plist>
EOF
}

# Writes the 8-key UUID manifest atomically (immune to partial reads and cfprefsd caching).
write_install_manifest() {
  local support_dir="$1" log_dir="$2" ep_file="$3" token_file="$4"
  local bridge_label="$5" bplist="$6" karabiner_label="$7" kplist="$8"
  local pkg_installed="$9"
  local pkg_xml="<false/>"
  if is_truthy "$pkg_installed"; then
    pkg_xml="<true/>"
  fi
  write_root_plist "$VHID_MANIFEST_PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>SDInstallSupportDir</key>
    <string>${support_dir}</string>
    <key>SDInstallLogDir</key>
    <string>${log_dir}</string>
    <key>SDInstallEndpointFile</key>
    <string>${ep_file}</string>
    <key>SDInstallTokenFile</key>
    <string>${token_file}</string>
    <key>SDInstallBridgeLabel</key>
    <string>${bridge_label}</string>
    <key>SDInstallBridgePlist</key>
    <string>${bplist}</string>
    <key>SDInstallKarabinerLabel</key>
    <string>${karabiner_label}</string>
    <key>SDInstallKarabinerPlist</key>
    <string>${kplist}</string>
    <key>SDInstallKarabinerPkgInstalled</key>
    ${pkg_xml}
</dict>
</plist>
EOF
}
