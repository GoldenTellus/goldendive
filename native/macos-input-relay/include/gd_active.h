// SPDX-License-Identifier: MIT
// gd_active.h — Active relay engine: classify -> enqueue -> emit VHID reports.
//
// Pure engine state that consumes an event record (extracted by the runtime or
// synthesized by tests), applies the existing goldendive whitelist / shape /
// IME / SystemDefined / offline rules, and emits VHID keyboard/pointing/reset
// reports through a bridge sink. Runtime layer supplies sender identity,
// foreground/window context, device IDs, SafetyGate input and a real
// gd_vhid_client-backed sink; unit tests supply mocked sinks and identities.
//
// Security defaults: non-whitelisted/pre-spoofed/IME/SystemDefined/offline
// events pass through untouched or normalized; relay only after sender +
// shape match; SafetyGate refusal blocks delivery; force-lock/offline never
// swallow input; queues and pending state are bounded.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_ACTIVE_H
#define GD_ACTIVE_H

#include "gd_cursor.h"
#include "gd_degraded.h"
#include "gd_dev_learn.h"
#include "gd_event.h"
#include "gd_f42_tunnel.h"
#include "gd_force_lock.h"
#include "gd_hid_keymap.h"
#include "gd_input_filter.h"
#include "gd_lease.h"
#include "gd_relay_queue.h"
#include "gd_safety_policy.h"
#include "gd_same_window.h"
#include "gd_tap_order.h"
#include "goldendive_vhid_proto.h"

#include <stdint.h>

#define GD_F42_TOKEN_DEFAULT 0x47444C52524C5931LL
#define GD_SCROLL_MIN_INTERVAL_USEC 14000ULL

// Output sink implemented by the real bridge client, the dry-run recorder or a
// test mock. Any callback may be NULL when the operation is unsupported.
typedef struct gd_bridge_sink {
    void *user;
    int (*status)(void *user, SDBridgeReply *out);
    int (*reset_all)(void *user);
    int (*keyboard)(void *user, uint8_t modifiers, const uint8_t keys6[6]);
    int (*pointing)(void *user, uint32_t buttons, int8_t dx, int8_t dy,
                    int8_t wheel_y, int8_t wheel_x);
    int (*warp)(void *user, double x, double y);
    int (*cursor_pos)(void *user, double *x, double *y);
} gd_bridge_sink;

typedef struct {
    int macos_major;
    int has_annotated_tap;
    int screen_recording_ready;
    int accessibility_ready;
    int64_t f42_token;
    int converge_sync;     // tests/--once: finish cursor convergence in flush
    int warp_fallback;     // allow CG warp fallback
    double warp_threshold_px;
} gd_active_config;

typedef struct {
    uint64_t events;
    uint64_t relayed;
    uint64_t passed;
    uint64_t consumed;
    uint64_t relay_reports;
    uint64_t relay_kbd;
    uint64_t relay_pointing;
    uint64_t relay_scroll;
    uint64_t resets;
    uint64_t resets_overflow;
    uint64_t resets_takeover;
    uint64_t resets_offline;
    uint64_t resets_recovery;
    uint64_t resets_exit;
    uint64_t watchdog_mouse_releases;
    uint64_t watchdog_kbd_releases;
    uint64_t f42_stamps;
    uint64_t f42_strips;
    uint64_t force_locks;
    uint64_t force_lock_denials;
    uint64_t safety_denials;
    uint64_t sender_rejections;
    uint64_t shape_rejections;
    uint64_t ime_bypass;
    uint64_t sysdef_passthrough;
    uint64_t tap_retired;
    uint64_t warp_fallbacks;
    uint64_t cursor_steps;
    uint64_t moves_coalesced;
    uint64_t evicted_moves;
    uint64_t dropped_moves;
    uint64_t scroll_deferred;
    uint64_t bridge_failures;
    uint64_t helper_noop;
} gd_active_counters;

typedef struct {
    int32_t type;
    int32_t tap_id;
    uint64_t generation;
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
    uint64_t cg_flags;
    double x;
    double y;
    int64_t scroll_dy;
    int64_t scroll_dx;
    int scroll_pixel;
    uint64_t timestamp_usec;
    int is_pure_unicode;
    int is_ime_sender;
    int hold_ms;
    int sender_resolved;
    gd_sender_identity sender;
} gd_active_event;

typedef struct {
    gd_decision decision;
    gd_shape_reason reason;
    int consumed;          // 1 => swallow original event (relay/safety deny)
    int normalized;        // 1 => runtime must write out_fields back
    int force_locked;
    gd_safety_verdict safety;
    gd_event_fields out_fields;
} gd_active_result;

typedef struct {
    gd_active_config cfg;
    gd_sender_whitelist whitelist;
    gd_relay_queue queue;
    gd_f42_tunnel f42;
    gd_watchdog watchdog;
    gd_force_lock force_lock;
    gd_dev_learn dev;
    gd_cursor_state cursor;
    gd_safety_policy safety;
    gd_degraded_state degraded;
    gd_active_counters counters;
    gd_safety_input last_safety;
    gd_safety_verdict last_safety_verdict;

    uint64_t generation;
    uint64_t now_usec;
    uint64_t events_seq;
    int backend_ready;
    int foreground_pid;
    int frontmost_window_id;

    uint32_t mouse_buttons;
    uint8_t kbd_explicit_mods;
    uint8_t kbd_mods;
    uint8_t kbd_keys6[GD_RELAY_KEYS6];
    int kbd_held;

    double cursor_x;
    double cursor_y;
    int cursor_known;
    int cursor_pending;
    double cursor_target_x;
    double cursor_target_y;

    int pending_wheel_y;
    int pending_wheel_x;
    uint64_t last_scroll_usec;
    uint64_t last_flush_usec;
} gd_active_engine;

void gd_active_config_init(gd_active_config *cfg);
void gd_active_engine_init(gd_active_engine *e, const gd_active_config *cfg);

int gd_active_add_sender(gd_active_engine *e, const gd_sender_identity *id);
void gd_active_set_safety_policy(gd_active_engine *e,
                                 const gd_safety_policy *p);
void gd_active_set_safety_query(gd_active_engine *e,
                                int (*query)(void *user, gd_safety_input *out),
                                void *user);
void gd_active_set_backend_ready(gd_active_engine *e, int ready);
void gd_active_set_window_context(gd_active_engine *e, int foreground_pid,
                                  int frontmost_window_id);
void gd_active_set_cursor(gd_active_engine *e, double x, double y, int known);
void gd_active_set_prereqs(gd_active_engine *e, int screen_recording_ready,
                           int accessibility_ready);
void gd_active_set_generation(gd_active_engine *e, uint64_t generation);
int gd_active_prereqs_ready(const gd_active_engine *e);

// Process one event. Fills `out`; returns out->decision. `sink` may be NULL in
// pure tests (reports are dropped, state still tracked).
gd_decision gd_active_process(gd_active_engine *e, const gd_active_event *ev,
                              const gd_bridge_sink *sink,
                              gd_active_result *out);

// Drain the bounded relay queue to the sink. Returns 0 on success, -1 after a
// bridge failure (engine transitions to offline fail-open + recovery reset).
int gd_active_flush(gd_active_engine *e, const gd_bridge_sink *sink);

// Periodic housekeeping: pending scroll budget, cursor stepping, watchdogs,
// force-lock timeouts, f42 expiry and deferred recovery reset.
void gd_active_tick(gd_active_engine *e, const gd_bridge_sink *sink,
                    uint64_t now_usec);

void gd_active_force_lock(gd_active_engine *e, gd_force_reason reason,
                          const gd_bridge_sink *sink, uint64_t now_usec);
void gd_active_force_release(gd_active_engine *e, const gd_bridge_sink *sink,
                             uint64_t now_usec);
void gd_active_reset_all(gd_active_engine *e, const gd_bridge_sink *sink,
                         uint64_t now_usec);
void gd_active_backend_failed(gd_active_engine *e, uint64_t now_usec);
void gd_active_exit_reset(gd_active_engine *e, const gd_bridge_sink *sink);
void gd_active_sync_counters(gd_active_engine *e);
gd_shape_reason gd_active_safety_reason(gd_safety_verdict v);

#endif // GD_ACTIVE_H
