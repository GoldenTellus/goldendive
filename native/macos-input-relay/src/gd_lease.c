// SPDX-License-Identifier: MIT
// gd_lease.c — hold_ms leases, anti-stick watchdog, physical takeover/offline.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/app/sd_hid_relay.m watchdog
// and src/app/sd_event_tap.m physical takeover / offline paths.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "gd_lease.h"
#include "gd_event.h"

#include <string.h>

uint32_t gd_hold_ms_clamp(int hold_ms) {
    if (hold_ms < 0) return 0;
    if ((uint32_t)hold_ms > GD_HOLD_MS_MAX) return GD_HOLD_MS_MAX;
    return (uint32_t)hold_ms;
}

void gd_watchdog_init(gd_watchdog *w) {
    if (!w) return;
    memset(w, 0, sizeof(*w));
}

void gd_watchdog_note_mouse(gd_watchdog *w, uint64_t now_usec) {
    if (w) w->last_mouse_usec = now_usec;
}

void gd_watchdog_note_keyboard(gd_watchdog *w, uint64_t now_usec) {
    if (w) w->last_kbd_usec = now_usec;
}

void gd_watchdog_set_held_mouse(gd_watchdog *w, uint32_t buttons_mask,
                                uint64_t now_usec) {
    if (!w) return;
    w->buttons_mask = buttons_mask;
    if (buttons_mask != 0) w->last_mouse_usec = now_usec;
    if (buttons_mask == 0 && w->lease_kind == GD_LEASE_MOUSE) {
        w->lease_kind = GD_LEASE_NONE;
        w->lease_expire_usec = 0;
    }
}

void gd_watchdog_set_held_keyboard(gd_watchdog *w, int held, uint64_t now_usec) {
    if (!w) return;
    w->kbd_held = held ? 1 : 0;
    if (w->kbd_held) w->last_kbd_usec = now_usec;
    if (!w->kbd_held && w->lease_kind == GD_LEASE_KEYBOARD) {
        w->lease_kind = GD_LEASE_NONE;
        w->lease_expire_usec = 0;
    }
}

void gd_lease_begin(gd_watchdog *w, gd_lease_kind kind, int hold_ms,
                    uint64_t now_usec) {
    if (!w) return;
    uint32_t ms = gd_hold_ms_clamp(hold_ms);
    if (kind == GD_LEASE_NONE || ms == 0) {
        w->lease_kind = GD_LEASE_NONE;
        w->lease_start_usec = 0;
        w->lease_expire_usec = 0;
        return;
    }
    w->lease_kind = kind;
    w->lease_start_usec = now_usec;
    w->lease_expire_usec = now_usec + (uint64_t)ms * 1000ULL;
}

uint64_t gd_lease_renew(gd_watchdog *w, gd_lease_kind kind, int hold_ms,
                        uint64_t now_usec) {
    if (!w || kind == GD_LEASE_NONE || w->lease_kind != kind) return 0;
    uint64_t hard_cap = w->lease_start_usec + (uint64_t)GD_HOLD_MS_MAX * 1000ULL;
    if (now_usec >= hard_cap) {
        w->lease_expire_usec = hard_cap;
        return hard_cap;
    }
    uint32_t ms = gd_hold_ms_clamp(hold_ms);
    if (ms == 0) return w->lease_expire_usec;
    uint64_t candidate = now_usec + (uint64_t)ms * 1000ULL;
    if (candidate > hard_cap) candidate = hard_cap;
    if (candidate > w->lease_expire_usec) w->lease_expire_usec = candidate;
    return w->lease_expire_usec;
}

void gd_lease_end(gd_watchdog *w, gd_lease_kind kind) {
    if (!w) return;
    if (w->lease_kind == kind || kind == GD_LEASE_NONE) {
        w->lease_kind = GD_LEASE_NONE;
        w->lease_start_usec = 0;
        w->lease_expire_usec = 0;
    }
}

int gd_lease_active(const gd_watchdog *w, gd_lease_kind kind, uint64_t now_usec) {
    if (!w || w->lease_kind != kind) return 0;
    return now_usec < w->lease_expire_usec;
}

uint64_t gd_lease_expire(const gd_watchdog *w) {
    return w ? w->lease_expire_usec : 0;
}

static uint64_t effective_deadline(uint64_t last_usec, uint64_t threshold_usec,
                                   const gd_watchdog *w, gd_lease_kind kind) {
    uint64_t deadline = (last_usec > 0 ? last_usec : 0) + threshold_usec;
    if (w->lease_kind == kind && w->lease_expire_usec > deadline) {
        deadline = w->lease_expire_usec;
    }
    return deadline;
}

uint64_t gd_watchdog_deadline(const gd_watchdog *w, gd_lease_kind kind) {
    if (!w) return 0;
    if (kind == GD_LEASE_MOUSE && w->buttons_mask != 0) {
        return effective_deadline(w->last_mouse_usec, GD_MOUSE_WATCHDOG_USEC,
                                  w, GD_LEASE_MOUSE);
    }
    if (kind == GD_LEASE_KEYBOARD && w->kbd_held) {
        return effective_deadline(w->last_kbd_usec, GD_KEYBOARD_WATCHDOG_USEC,
                                  w, GD_LEASE_KEYBOARD);
    }
    return 0;
}

void gd_watchdog_tick(gd_watchdog *w, uint64_t now_usec,
                      gd_watchdog_action *out_action) {
    gd_watchdog_action action;
    memset(&action, 0, sizeof(action));
    if (!w) {
        if (out_action) *out_action = action;
        return;
    }
    if (w->buttons_mask != 0) {
        uint64_t deadline = gd_watchdog_deadline(w, GD_LEASE_MOUSE);
        if (deadline != 0 && now_usec >= deadline) {
            w->buttons_mask = 0;
            action.release_mouse = 1;
            if (w->lease_kind == GD_LEASE_MOUSE) {
                w->lease_kind = GD_LEASE_NONE;
                w->lease_expire_usec = 0;
            }
        }
    }
    if (w->kbd_held) {
        uint64_t deadline = gd_watchdog_deadline(w, GD_LEASE_KEYBOARD);
        if (deadline != 0 && now_usec >= deadline) {
            w->kbd_held = 0;
            action.release_keyboard = 1;
            if (w->lease_kind == GD_LEASE_KEYBOARD) {
                w->lease_kind = GD_LEASE_NONE;
                w->lease_expire_usec = 0;
            }
        }
    }
    action.recovery_reset = w->recovery_reset;
    if (out_action) *out_action = action;
}

void gd_watchdog_clear_recovery(gd_watchdog *w) {
    if (w) w->recovery_reset = 0;
}

int gd_physical_takeover_needed(int physical_non_vhid, int vhid_held,
                                int dev_id_known, int32_t event_type,
                                uint16_t keycode) {
    if (!physical_non_vhid || !vhid_held || !dev_id_known) return 0;
    switch (event_type) {
        case GD_EVT_LEFT_DOWN: case GD_EVT_LEFT_UP:
        case GD_EVT_RIGHT_DOWN: case GD_EVT_RIGHT_UP:
        case GD_EVT_OTHER_DOWN: case GD_EVT_OTHER_UP:
        case GD_EVT_KEY_DOWN: {
            if (event_type == GD_EVT_KEY_DOWN) return keycode == 53 ? 1 : 0;
            return 1;
        }
        default:
            return 0;
    }
}

gd_failsafe_action gd_offline_failsafe(int backend_ready, int vhid_buttons_active,
                                       int vhid_kbd_active) {
    gd_failsafe_action a;
    memset(&a, 0, sizeof(a));
    a.should_pass_through = 1; // fail-open: never swallow input offline
    if (!backend_ready) {
        a.should_reset = (vhid_buttons_active || vhid_kbd_active) ? 1 : 0;
    }
    return a;
}
