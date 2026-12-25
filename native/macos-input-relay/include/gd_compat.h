// SPDX-License-Identifier: MIT
// gd_compat.h — Centralized macOS version policy for input taps/SystemDefined.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/common/sd_macos_compat.*.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#ifndef GD_COMPAT_H
#define GD_COMPAT_H

#include <stdint.h>

typedef struct {
    int32_t major;
    int32_t minor;
    int32_t patch;
} gd_macos_version;

#define GD_EVENT_MASK_BIT(type) (1ULL << (type))

// Goldendive 1.0 targets macOS 14+. SystemDefined (type 14) is excluded from
// the AnnotatedSession tap and normalized at Session so volume/brightness keys
// are never blocked (docs/scope.md C-08).
int gd_sysdef_excluded_from_annotated(int32_t major);

uint64_t gd_annotated_tap_mask(uint64_t base_mask, int exclude_sysdef);

// Non-zero if normalization is deferred at this tap (HID head defers to Session).
int gd_sysdef_normalize_deferred(int exclude_sysdef, int32_t tap_id);

// Exit tap for SystemDefined: Session when excluded, Annotated otherwise.
int32_t gd_sysdef_exit_tap_id(int exclude_sysdef);

// SLS window capture options policy (0x4 macOS 14; 0x5 macOS 15+/26+).
uint32_t gd_sls_window_capture_options(int32_t major, int32_t minor);

// Parse a "14.5.1" style version string; returns 0 on success.
int gd_parse_version(const char *s, gd_macos_version *out);

#endif // GD_COMPAT_H
