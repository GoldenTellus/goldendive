// SPDX-License-Identifier: MIT
// gd_degraded.c — degraded flags/counts.

#include "gd_degraded.h"

#include <string.h>

void gd_degraded_init(gd_degraded_state *s) {
    if (s) memset(s, 0, sizeof(*s));
}

void gd_degraded_add(gd_degraded_state *s, gd_degraded_reason reason,
                     uint64_t count) {
    if (!s || reason <= GD_DEGRADED_NONE || reason >= GD_DEGRADED_REASON_COUNT) {
        return;
    }
    s->counts[reason] += count;
}

void gd_degraded_inc(gd_degraded_state *s, gd_degraded_reason reason) {
    gd_degraded_add(s, reason, 1);
}

uint64_t gd_degraded_count(const gd_degraded_state *s,
                           gd_degraded_reason reason) {
    if (!s || reason <= GD_DEGRADED_NONE || reason >= GD_DEGRADED_REASON_COUNT) {
        return 0;
    }
    return s->counts[reason];
}

int gd_degraded_any(const gd_degraded_state *s) {
    if (!s) return 0;
    for (int i = 1; i < GD_DEGRADED_REASON_COUNT; i++) {
        if (s->counts[i] != 0) return 1;
    }
    return 0;
}

const char *gd_degraded_reason_name(gd_degraded_reason reason) {
    switch (reason) {
        case GD_DEGRADED_BACKEND_OFFLINE: return "backend_offline";
        case GD_DEGRADED_POSTTOPID_KEYBOARD: return "postToPid.keyboard.invisible";
        case GD_DEGRADED_POSTTOPID_MOUSE: return "postToPid.mouse.invisible";
        case GD_DEGRADED_SKYLIGHT_KEYBOARD: return "skylight.keyboard.invisible";
        case GD_DEGRADED_SKYLIGHT_MOUSE: return "skylight.mouse.invisible";
        case GD_DEGRADED_SKYLIGHT_SCROLL: return "skylight.scroll.invisible";
        case GD_DEGRADED_SLPS: return "slps.invisible";
        case GD_DEGRADED_SYSTEM_DEFINED: return "systemDefined.invisible";
        case GD_DEGRADED_IME: return "ime.invisible";
        case GD_DEGRADED_TAP_NOT_LISTENING: return "tap.not_listening";
        default: return "none";
    }
}
