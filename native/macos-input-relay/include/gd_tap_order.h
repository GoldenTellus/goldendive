// SPDX-License-Identifier: MIT
// gd_tap_order.h — Tap ordering audit, own listen-only registry, reseat limiter
// and fallback/rebuild policy.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/common/sd_tap_order.h and
// src/app/sd_event_tap.m reseat/health state machines.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#ifndef GD_TAP_ORDER_H
#define GD_TAP_ORDER_H

#include <stdint.h>
#include <sys/types.h>

#define GD_TAP_COUNT 5

// Portable projection of CGEventTapInformation (newest-first list order).
typedef struct {
    uint32_t event_tap_id;
    int32_t tap_point;            // kCGHIDEventTap / kCGSessionEventTap / kCGAnnotatedSessionEventTap
    uint32_t options;             // 0 = default/filter, 1 = listen-only
    uint64_t events_of_interest;
    pid_t tapping_pid;
    pid_t process_being_tapped;   // 0 = global tap
    int enabled;
} gd_tap_info;

// Registry of our own listen-only taps (voice key / pointer / probe / test).
// They overlap event masks but must never be treated as foreign taps.
#define GD_OWN_TAP_CAP 8
typedef struct {
    uint32_t tap_id;
    int32_t tap_point;
    uint64_t mask;
    pid_t pid;
    int listen_only;
} gd_own_tap;

typedef struct {
    gd_own_tap items[GD_OWN_TAP_CAP];
    int count;
    int ignore_any_same_pid_listen_only;
} gd_own_tap_registry;

void gd_own_tap_registry_init(gd_own_tap_registry *reg);
int gd_own_tap_registry_add(gd_own_tap_registry *reg, const gd_own_tap *tap);
int gd_own_tap_registry_contains(const gd_own_tap_registry *reg,
                                 const gd_tap_info *info);

// Returns 1 if an enabled foreign tap overlapping `my_mask` was created more
// recently (appears earlier in the newest-first list) than our own tap at
// `tap_point` with eventsOfInterest == my_mask.
int gd_tap_list_has_newer_foreign(const gd_tap_info *list, uint32_t count,
                                  pid_t my_pid, int32_t tap_point,
                                  uint64_t my_mask,
                                  const gd_own_tap_registry *own_taps);

// Sliding-window reseat limiter: 100ms minimum gap, at most 8 reseats in 2s,
// then a 2s backoff (matches upstream SD_TAP_RESEAT_*).
#define GD_TAP_RESEAT_MIN_GAP_USEC   100000ULL
#define GD_TAP_RESEAT_WINDOW_USEC    2000000ULL
#define GD_TAP_RESEAT_BACKOFF_USEC   2000000ULL
#define GD_TAP_RESEAT_BURST_MAX      8

typedef struct {
    uint64_t recent_usec[GD_TAP_RESEAT_BURST_MAX];
    int count;
    uint64_t last_allowed_usec;
    uint64_t backoff_until_usec;
} gd_tap_reseat_limiter;

void gd_tap_reseat_limiter_init(gd_tap_reseat_limiter *lim);
int gd_tap_reseat_limiter_allow(gd_tap_reseat_limiter *lim, uint64_t now_usec);

// Five-tap set invariant ("all 5 or release all and retry in 1s").
enum {
    GD_TAP_BIT_HID = 1u << 0,
    GD_TAP_BIT_SESSION = 1u << 1,
    GD_TAP_BIT_SESSION_TAIL = 1u << 2,
    GD_TAP_BIT_ANNOTATED_HEAD = 1u << 3,
    GD_TAP_BIT_ANNOTATED = 1u << 4,
    GD_TAP_BIT_ALL = 0x1Fu,
};
int gd_tap_five_set_complete(unsigned created_mask);
uint32_t gd_tap_health_interval_ms(int taps_ready, int prereqs_ready);
int gd_tap_disabled_requires_rebuild(int reenable_all_ok);

// Generation guard for retired taps draining in-flight Mach messages.
typedef struct {
    uint64_t hid_gen;
    uint64_t session_tail_gen;
    uint64_t annotated_head_gen;
    uint64_t annotated_gen;
} gd_tap_generations;

void gd_tap_generations_init(gd_tap_generations *g);
uint64_t gd_tap_generation_bump(uint64_t *slot);
int gd_tap_generation_is_current(const gd_tap_generations *g, int32_t tap_id,
                                 uint64_t tap_gen);

// Retry/backoff decision for incomplete tap set.
typedef struct {
    int consecutive_failures;
    uint64_t next_attempt_usec;
} gd_tap_retry_state;

void gd_tap_retry_init(gd_tap_retry_state *r);
void gd_tap_retry_failed(gd_tap_retry_state *r, uint64_t now_usec);
int gd_tap_retry_due(const gd_tap_retry_state *r, uint64_t now_usec);
void gd_tap_retry_succeeded(gd_tap_retry_state *r);

#endif // GD_TAP_ORDER_H
