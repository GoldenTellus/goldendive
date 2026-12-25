// SPDX-License-Identifier: MIT
// gd_compat.c — macOS version policy helpers.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/common/sd_macos_compat.*.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "gd_compat.h"
#include "gd_event.h"

#include <stddef.h>

int gd_sysdef_excluded_from_annotated(int32_t major) {
    return major >= 14 ? 1 : 0;
}

uint64_t gd_annotated_tap_mask(uint64_t base_mask, int exclude_sysdef) {
    if (!exclude_sysdef) return base_mask;
    return base_mask & ~GD_EVENT_MASK_BIT(GD_EVT_SYSTEM_DEFINED);
}

int gd_sysdef_normalize_deferred(int exclude_sysdef, int32_t tap_id) {
    if (!exclude_sysdef) return 0;
    return tap_id == GD_TAP_HID ? 1 : 0;
}

int32_t gd_sysdef_exit_tap_id(int exclude_sysdef) {
    return exclude_sysdef ? GD_TAP_SESSION : GD_TAP_ANNOTATED;
}

uint32_t gd_sls_window_capture_options(int32_t major, int32_t minor) {
    (void)minor;
    return major >= 15 ? 0x5u : 0x4u;
}

int gd_parse_version(const char *s, gd_macos_version *out) {
    if (!s || !out) return -1;
    int32_t parts[3] = {0, 0, 0};
    int idx = 0;
    const char *p = s;
    while (*p && idx < 3) {
        if (*p < '0' || *p > '9') {
            if (idx == 0) return -1;
            break;
        }
        int32_t v = 0;
        while (*p >= '0' && *p <= '9') {
            v = v * 10 + (*p - '0');
            if (v > 100000) return -1;
            p++;
        }
        parts[idx++] = v;
        if (*p == '.') {
            p++;
        } else {
            break;
        }
    }
    if (idx == 0) return -1;
    out->major = parts[0];
    out->minor = parts[1];
    out->patch = parts[2];
    return 0;
}
