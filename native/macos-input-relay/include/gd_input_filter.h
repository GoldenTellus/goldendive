// SPDX-License-Identifier: MIT
// gd_input_filter.h — Sender whitelist + event-shape classifier + exit assertions.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/common/sd_input_filter.h and
// src/app/sd_event_tap.m classification paths. goldendive replaces Skypro's
// default "all f41>0 and pre-spoofed f41==0/f87==0 relay" with a sender
// identity whitelist + shape whitelist (docs/scope.md C-08).
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#ifndef GD_INPUT_FILTER_H
#define GD_INPUT_FILTER_H

#include "gd_event.h"
#include "gd_hid_keymap.h"

#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>

#define GD_SENDER_ID_MAX   128
#define GD_SENDER_TEAM_MAX 32
#define GD_WHITELIST_CAP   8

// Policy bits occupy the high byte of identity_flags so they never collide
// with SecCode identity facts read from the kernel.
enum {
    GD_SENDER_REQUIRE_VALID_SIGNATURE = 1u << 8,
    GD_SENDER_REQUIRE_TEAM_ID         = 1u << 9,
};

enum {
    GD_IDENTITY_FLAG_VALID_SIGNATURE = 1u << 0,
    GD_IDENTITY_FLAG_ADHOC           = 1u << 1,
    GD_IDENTITY_FLAG_PLATFORM_BINARY = 1u << 2,
};

typedef struct {
    pid_t pid;
    uint64_t start_sec;
    uint64_t start_usec;
    char identifier[GD_SENDER_ID_MAX]; // SecCode signing identifier / bundle id
    char team_id[GD_SENDER_TEAM_MAX];  // Team ID (empty for ad-hoc builds)
    uint32_t identity_flags;           // GD_IDENTITY_FLAG_*
} gd_sender_identity;

typedef struct {
    gd_sender_identity entries[GD_WHITELIST_CAP];
    int count;
    int systemwide_opt_in; // explicit UI opt-in; never implied by whitelist
} gd_sender_whitelist;

// Input-method path filter (port of sdIsInputMethodPath; rejects ".." traversal).
int gd_is_input_method_path(const char *path);

// Pure event-type predicates.
int gd_event_is_keyboard(int32_t type);
int gd_event_is_pointer_move_or_button(int32_t type);
int gd_event_is_pointer(int32_t type);
int gd_event_is_system_defined(int32_t type);
const char *gd_event_type_name(int32_t type);
const char *gd_decision_name(gd_decision d);
const char *gd_shape_reason_name(gd_shape_reason r);

// Sender identity whitelist. Matching is fail-closed: PID + start time must
// match exactly, identifier must match, and Team ID/signature are required when
// configured on the entry.
int gd_sender_identity_valid(const gd_sender_identity *id);
void gd_whitelist_init(gd_sender_whitelist *wl, int systemwide_opt_in);
int gd_whitelist_add(gd_sender_whitelist *wl, const gd_sender_identity *id);
int gd_whitelist_matches(const gd_sender_whitelist *wl, const gd_sender_identity *candidate);

// Classify an event for the relay pipeline.
// `out_reason` receives the shape reason (optional).
gd_decision gd_classify_event(const gd_event_fields *ev,
                              const gd_classify_ctx *ctx,
                              gd_shape_reason *out_reason);

// True when this tap is the final normalization/exit tap for the event type.
int gd_is_exit_tap(int32_t type, int32_t tap_id, int has_annotated_tap,
                   int macos_excludes_sysdef_annotated);

// Exit invariant f41==0 && f87!=0 && f42==0 && f45==1 (docs/scope.md C-08).
int gd_exit_invariant_ok(const gd_event_fields *ev);

// Normalize a passthrough event at the exit tap (clears f42/f41, restores f45=1,
// fills learned device ID when missing, f7=3 for mouse events). Returns 1 if any
// field changed.
int gd_exit_normalize(gd_event_fields *ev, int64_t learned_keyboard_dev,
                      int64_t learned_mouse_dev);

// Normalize a pure synthetic record for offline/unit tests.
void gd_event_fields_init(gd_event_fields *ev, int32_t type);
void gd_classify_ctx_init(gd_classify_ctx *ctx);

#endif // GD_INPUT_FILTER_H
