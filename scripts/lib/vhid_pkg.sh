#!/bin/bash
# SPDX-License-Identifier: MIT
# vhid_pkg.sh — Karabiner v9 package location, staging, cache, and verification.
#
# Ported/adapted from Skypro v0.0.6 (155208f) scripts/install_vhid.sh
# (verify_karabiner_pkg and package staging). Copyright (c) 2026 tu95 — MIT
# License; see LICENSES/Skypro-MIT.txt. Modifications Copyright (c) 2026
# goldendive contributors.
#
# Requires vhid_common.sh to be sourced first.

karabiner_pkg_cache_path() {
  printf '%s/%s\n' "$VHID_PKG_CACHE_DIR" "$VHID_PKG_NAME"
}

# Prints a package path and returns 0, returns 1 when none found, or returns 2
# when an explicit local argument was supplied but is missing/unreadable.
find_karabiner_pkg_source() {
  local dir="$1" pkg_arg="${2:-}"
  if [[ -n "$pkg_arg" ]]; then
    if [[ ! -f "$pkg_arg" || ! -r "$pkg_arg" ]]; then
      echo "ERROR: specified Karabiner driver package not found: $pkg_arg" >&2
      return 2
    fi
    printf '%s\n' "$pkg_arg"
    return 0
  fi
  local cand
  for cand in \
    "$dir/$VHID_PKG_NAME" \
    "$dir/../Resources/$VHID_PKG_NAME" \
    "$dir/../$VHID_PKG_NAME" \
    "$(karabiner_pkg_cache_path)"; do
    if [[ -f "$cand" && ! -L "$cand" && -r "$cand" ]]; then
      printf '%s\n' "$cand"
      return 0
    fi
  done
  return 1
}

verify_karabiner_pkg() {
  local pkg="$1"
  if [[ ! -f "$pkg" || -L "$pkg" ]]; then
    echo "ERROR: Karabiner driver package not found." >&2
    return 1
  fi
  local actual
  if ! actual="$(shasum -a 256 -- "$pkg" | awk '{print $1}')"; then
    echo "ERROR: failed to compute SHA-256 of Karabiner driver package." >&2
    return 1
  fi
  if [[ "$actual" != "$VHID_PKG_SHA256" ]]; then
    echo "ERROR: Karabiner driver package SHA-256 mismatch (expected ${VHID_PKG_SHA256}, got ${actual})." >&2
    return 1
  fi
  local sig=""
  if ! sig="$(pkgutil --check-signature "$pkg" 2>&1)"; then
    echo "ERROR: pkgutil --check-signature failed for Karabiner driver package." >&2
    printf '%s\n' "$sig" | grep -E 'Status:|Notarization:|Developer ID|TeamIdentifier' >&2 || true
    return 1
  fi
  if ! printf '%s\n' "$sig" | grep -Eq 'Status:[[:space:]]*signed by a developer certificate issued by Apple for distribution' || \
     ! printf '%s\n' "$sig" | grep -Eq "Developer ID Installer:.*\(${VHID_KARABINER_TEAM_ID}\)"; then
    echo "ERROR: Karabiner driver package is not signed by the expected Developer ID Installer (team ${VHID_KARABINER_TEAM_ID})." >&2
    printf '%s\n' "$sig" | grep -E 'Status:|Notarization:|Developer ID|TeamIdentifier' >&2 || true
    return 1
  fi
  return 0
}

# Best-effort root-only cache of an already-verified package (0600, dir 0700).
cache_verified_pkg() {
  local verified="$1"
  local cache_path
  cache_path="$(karabiner_pkg_cache_path)"
  if [[ "$verified" == "$cache_path" ]]; then
    return 0
  fi
  if [[ -L "$VHID_PKG_CACHE_DIR" ]]; then
    echo "Warning: refusing to use symlinked package cache dir: $VHID_PKG_CACHE_DIR" >&2
    return 0
  fi
  if ! (umask 077 && mkdir -p -- "$VHID_PKG_CACHE_DIR"); then
    return 0
  fi
  chown root:wheel "$VHID_PKG_CACHE_DIR" 2>/dev/null || true
  chmod 700 "$VHID_PKG_CACHE_DIR" 2>/dev/null || true
  local tmp
  tmp="$(mktemp "${VHID_PKG_CACHE_DIR}/.${VHID_PKG_NAME}.XXXXXX" 2>/dev/null)" || return 0
  if cp -- "$verified" "$tmp" && chown root:wheel "$tmp" && chmod 600 "$tmp" && mv -f -- "$tmp" "$cache_path"; then
    echo "Cached verified Karabiner driver package at $cache_path"
  else
    rm -f -- "$tmp" 2>/dev/null || true
  fi
}

# Copy/download into the root-only staging path, verify SHA-256 + signer, then cache.
stage_karabiner_pkg() {
  local dir="$1" pkg_arg="${2:-}" staged="$3"
  local src="" src_rc=0
  if src="$(find_karabiner_pkg_source "$dir" "$pkg_arg")"; then
    echo "Using Karabiner driver package: $src"
    cp -- "$src" "$staged"
  else
    src_rc=$?
    if [[ "$src_rc" -eq 2 ]]; then
      return 1
    fi
    echo "Downloading notarized Karabiner driver package..."
    if ! curl -fsSL --retry 2 --proto '=https' --proto-redir '=https' "$VHID_PKG_URL" -o "$staged"; then
      echo "ERROR: failed to download Karabiner driver package from ${VHID_PKG_URL}" >&2
      return 1
    fi
  fi
  chown root:wheel "$staged"
  chmod 600 "$staged"
  if ! verify_karabiner_pkg "$staged"; then
    echo "ERROR: refusing to install unverified Karabiner driver package." >&2
    return 1
  fi
  cache_verified_pkg "$staged"
  return 0
}
