// SPDX-License-Identifier: MIT
// gd_event_tap.h — Listen-only tap registration/observation for the probe.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/app/sd_event_tap.m tap
// creation/health paths; goldendive registers listen-only taps for visibility
// measurement and tracks them as own taps (never foreign).
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#ifndef GD_EVENT_TAP_H
#define GD_EVENT_TAP_H

#include "gd_tap_order.h"

#include <stddef.h>
#include <stdint.h>

enum {
    GD_LISTEN_HID = 1u << 0,
    GD_LISTEN_SESSION = 1u << 1,
    GD_LISTEN_ANNOTATED = 1u << 2,
    GD_LISTEN_ALL = GD_LISTEN_HID | GD_LISTEN_SESSION | GD_LISTEN_ANNOTATED,
};

// Privacy-safe event record: field numbers, keycode/usage and coordinates only.
// Never carries Unicode text or clipboard/password content.
typedef struct {
    uint64_t seq;
    uint64_t timestamp_usec;
    int32_t type;
    int32_t tap_id;
    int32_t source_state;     // f45 (kCGEventSourceStateID)
    int64_t f7;
    int64_t f40;
    int64_t f41;
    int64_t f42;
    int64_t f45;
    int64_t f51;
    int64_t f87;
    int64_t f91;
    int64_t f92;
    int64_t f101;
    uint16_t keycode;
    uint8_t hid_usage;
    double x;
    double y;
    int64_t scroll_dy;
    int64_t scroll_dx;
} gd_listen_event;

typedef void (*gd_listen_event_cb)(const gd_listen_event *ev, void *user);

typedef struct gd_listen_taps gd_listen_taps;

// Create listen-only taps for `points_mask`. `created_mask` receives which taps
// were created; returns 0 on success (at least one tap), -1 on total failure or
// missing permissions (errbuf filled with a JSON-safe diagnostic).
int gd_listen_taps_create(unsigned points_mask, gd_listen_event_cb cb,
                          void *user, gd_listen_taps **out_taps,
                          unsigned *out_created_mask,
                          char *errbuf, size_t errcap);

// Run the tap run loop for `duration_ms` (0 = until gd_listen_taps_stop).
void gd_listen_taps_run(gd_listen_taps *taps, int duration_ms);
void gd_listen_taps_stop(gd_listen_taps *taps);
unsigned gd_listen_taps_created_mask(const gd_listen_taps *taps);
uint64_t gd_listen_taps_disabled_count(const gd_listen_taps *taps);
void gd_listen_taps_destroy(gd_listen_taps *taps);

int gd_listen_access_preflight(void);
int gd_post_access_preflight(void);
const char *gd_source_state_name(int64_t source_state);

// Register this process's live listen-only taps in `reg` (queried via CGGetEventTapList).
void gd_own_tap_register_current_process(gd_own_tap_registry *reg);

#endif // GD_EVENT_TAP_H
