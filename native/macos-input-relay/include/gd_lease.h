// SPDX-License-Identifier: MIT
// gd_lease.h — Explicit input lease (hold_ms 0–5000), anti-stick watchdogs
// (mouse 1.5s / keyboard 3s), physical-takeover and offline fail-safe.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/app/sd_hid_relay.m watchdog
// and src/app/sd_event_tap.m physical takeover / offline paths. The explicit
// lease is a goldendive C-08 addition coordinating hold_ms with the watchdog.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#ifndef GD_LEASE_H
#define GD_LEASE_H

#include <stdint.h>

#define GD_HOLD_MS_MAX            5000u
#define GD_MOUSE_WATCHDOG_USEC   1500000ULL
#define GD_KEYBOARD_WATCHDOG_USEC 3000000ULL

typedef enum {
    GD_LEASE_NONE = 0,
    GD_LEASE_MOUSE = 1,
    GD_LEASE_KEYBOARD = 2,
} gd_lease_kind;

typedef struct {
    uint32_t buttons_mask;      // held virtual mouse buttons
    int kbd_held;               // held virtual keyboard/modifiers
    uint64_t last_mouse_usec;
    uint64_t last_kbd_usec;
    gd_lease_kind lease_kind;
    uint64_t lease_start_usec;
    uint64_t lease_expire_usec;
    int recovery_reset; // deferred VHID recovery reset pending confirmation
} gd_watchdog;

typedef struct {
    int release_mouse;
    int release_keyboard;
    int recovery_reset; // release IPC failed earlier / needs deferred reset
} gd_watchdog_action;

typedef struct {
    int should_reset;
    int should_pass_through;
} gd_failsafe_action;

uint32_t gd_hold_ms_clamp(int hold_ms);

void gd_watchdog_init(gd_watchdog *w);
void gd_watchdog_note_mouse(gd_watchdog *w, uint64_t now_usec);
void gd_watchdog_note_keyboard(gd_watchdog *w, uint64_t now_usec);
void gd_watchdog_set_held_mouse(gd_watchdog *w, uint32_t buttons_mask,
                                uint64_t now_usec);
void gd_watchdog_set_held_keyboard(gd_watchdog *w, int held, uint64_t now_usec);

// Explicit input lease: hold_ms is clamped to 0..5000. A 0ms lease leaves the
// default watchdog (1.5s mouse / 3s keyboard) in effect.
void gd_lease_begin(gd_watchdog *w, gd_lease_kind kind, int hold_ms,
                    uint64_t now_usec);
// Renewal extends expiry up to lease_start + 5000ms (hard fail-safe cap), even
// when a caller repeatedly sends hold_ms. Returns the resulting expiry.
uint64_t gd_lease_renew(gd_watchdog *w, gd_lease_kind kind, int hold_ms,
                        uint64_t now_usec);
void gd_lease_end(gd_watchdog *w, gd_lease_kind kind);
int gd_lease_active(const gd_watchdog *w, gd_lease_kind kind, uint64_t now_usec);
uint64_t gd_lease_expire(const gd_watchdog *w);

// Effective release deadline for a kind (max of default watchdog and active
// lease). Returns 0 when not held.
uint64_t gd_watchdog_deadline(const gd_watchdog *w, gd_lease_kind kind);

// Tick the watchdog. Applies releases to `w` and reports what must be emitted.
// `recovery_reset` stays 1 until the runtime confirms a deferred ResetAll.
void gd_watchdog_tick(gd_watchdog *w, uint64_t now_usec,
                      gd_watchdog_action *out_action);
void gd_watchdog_clear_recovery(gd_watchdog *w);

// Physical non-VHID mouse button or Esc while VHID state is held => immediate
// ResetAll then pass the physical event through untouched.
int gd_physical_takeover_needed(int physical_non_vhid, int vhid_held,
                                int dev_id_known, int32_t event_type,
                                uint16_t keycode);

// Offline fail-open: never consume input; if held state exists, reset it.
gd_failsafe_action gd_offline_failsafe(int backend_ready, int vhid_buttons_active,
                                       int vhid_kbd_active);

#endif // GD_LEASE_H
