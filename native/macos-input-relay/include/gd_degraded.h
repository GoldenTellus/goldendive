// SPDX-License-Identifier: MIT
// gd_degraded.h — goldendive degraded{reasons[],counts} visibility state.
//
// Upstream Skypro did not have a structured degraded state; goldendive adds it
// per docs/scope.md C-08 for visibility-matrix fallbacks (T2/T3) and offline.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_DEGRADED_H
#define GD_DEGRADED_H

#include <stdint.h>

typedef enum {
    GD_DEGRADED_NONE = 0,
    GD_DEGRADED_BACKEND_OFFLINE,
    GD_DEGRADED_POSTTOPID_KEYBOARD,
    GD_DEGRADED_POSTTOPID_MOUSE,
    GD_DEGRADED_SKYLIGHT_KEYBOARD,
    GD_DEGRADED_SKYLIGHT_MOUSE,
    GD_DEGRADED_SKYLIGHT_SCROLL,
    GD_DEGRADED_SLPS,
    GD_DEGRADED_SYSTEM_DEFINED,
    GD_DEGRADED_IME,
    GD_DEGRADED_TAP_NOT_LISTENING,
    GD_DEGRADED_REASON_COUNT
} gd_degraded_reason;

typedef struct {
    uint64_t counts[GD_DEGRADED_REASON_COUNT];
} gd_degraded_state;

void gd_degraded_init(gd_degraded_state *s);
void gd_degraded_add(gd_degraded_state *s, gd_degraded_reason reason,
                     uint64_t count);
void gd_degraded_inc(gd_degraded_state *s, gd_degraded_reason reason);
uint64_t gd_degraded_count(const gd_degraded_state *s,
                           gd_degraded_reason reason);
int gd_degraded_any(const gd_degraded_state *s);
const char *gd_degraded_reason_name(gd_degraded_reason reason);

#endif // GD_DEGRADED_H
