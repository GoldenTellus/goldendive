// SPDX-License-Identifier: MIT
// gd_f42_tunnel.h — f42 userData token tunnel with 1.5s TTL (450ms watchdog).
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/app/sd_hid_relay.m and
// src/app/sd_event_tap.m (gCarryF42 / sdSetCarryF42 / sdSetF42).
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#ifndef GD_F42_TUNNEL_H
#define GD_F42_TUNNEL_H

#include <stdint.h>

#define GD_F42_TTL_USEC          1500000ULL
#define GD_F42_WATCHDOG_TTL_USEC  450000ULL

typedef struct {
    int64_t carry;
    uint64_t expire_usec;
} gd_f42_tunnel;

void gd_f42_init(gd_f42_tunnel *t);
void gd_f42_clear(gd_f42_tunnel *t);
void gd_f42_set(gd_f42_tunnel *t, int64_t token, uint64_t now_usec);
int gd_f42_active(const gd_f42_tunnel *t, uint64_t now_usec);
uint64_t gd_f42_expire(const gd_f42_tunnel *t);
int64_t gd_f42_carry(const gd_f42_tunnel *t);

// Extend TTL by 1.5s from now only while token is still live (used before each
// VHID report so long drags/scrolls keep the tunnel alive).
void gd_f42_refresh(gd_f42_tunnel *t, uint64_t now_usec);

// Re-arm a short 450ms TTL before watchdog auto-release reports so cleanup
// events carry the agent's tag instead of looking like human input.
void gd_f42_rearm_for_watchdog(gd_f42_tunnel *t, uint64_t now_usec);

// Should a VHID-origin event receive the tunneled token at HID/Session taps?
int gd_f42_should_stamp(const gd_f42_tunnel *t, uint64_t now_usec,
                        int64_t existing_f42, int is_vhid_dev, int tap_id);

// Set f42 while clearing the f101 0x02 lock bit (upstream sdSetF42).
void gd_f42_apply_fields(int64_t *f101, int64_t *f42, int64_t value);

#endif // GD_F42_TUNNEL_H
