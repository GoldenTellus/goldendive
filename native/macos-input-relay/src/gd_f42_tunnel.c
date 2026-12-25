// SPDX-License-Identifier: MIT
// gd_f42_tunnel.c — f42 userData tunnel TTL logic.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/app/sd_hid_relay.m and
// src/app/sd_event_tap.m. Modifications Copyright (c) 2026 goldendive contributors.

#include "gd_f42_tunnel.h"

#include <string.h>

void gd_f42_init(gd_f42_tunnel *t) {
    if (!t) return;
    memset(t, 0, sizeof(*t));
}

void gd_f42_clear(gd_f42_tunnel *t) {
    if (!t) return;
    t->carry = 0;
    t->expire_usec = 0;
}

void gd_f42_set(gd_f42_tunnel *t, int64_t token, uint64_t now_usec) {
    if (!t) return;
    if (token == 0) {
        gd_f42_clear(t);
        return;
    }
    t->carry = token;
    t->expire_usec = now_usec + GD_F42_TTL_USEC;
}

int gd_f42_active(const gd_f42_tunnel *t, uint64_t now_usec) {
    if (!t || t->carry == 0) return 0;
    return now_usec < t->expire_usec;
}

uint64_t gd_f42_expire(const gd_f42_tunnel *t) {
    return t ? t->expire_usec : 0;
}

int64_t gd_f42_carry(const gd_f42_tunnel *t) {
    return t ? t->carry : 0;
}

void gd_f42_refresh(gd_f42_tunnel *t, uint64_t now_usec) {
    if (!t || t->carry == 0) return;
    if (now_usec < t->expire_usec) {
        t->expire_usec = now_usec + GD_F42_TTL_USEC;
    }
}

void gd_f42_rearm_for_watchdog(gd_f42_tunnel *t, uint64_t now_usec) {
    if (!t || t->carry == 0) return;
    t->expire_usec = now_usec + GD_F42_WATCHDOG_TTL_USEC;
}

int gd_f42_should_stamp(const gd_f42_tunnel *t, uint64_t now_usec,
                        int64_t existing_f42, int is_vhid_dev, int tap_id) {
    if (!t || !is_vhid_dev) return 0;
    if (existing_f42 != 0) return 0;
    if (tap_id != 1 && tap_id != 2) return 0; // HID head / Session head only
    if (!gd_f42_active(t, now_usec)) return 0;
    return 1;
}

void gd_f42_apply_fields(int64_t *f101, int64_t *f42, int64_t value) {
    if (f101 && (*f101 & 0x02LL)) {
        *f101 &= ~0x02LL;
    }
    if (f42) *f42 = value;
}
