// SPDX-License-Identifier: MIT
// gd_event.h — Pure event-shape/classification types for goldendive input relay.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/app/sd_event_tap.m and
// src/common/*; goldendive security boundaries per docs/scope.md C-08.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#ifndef GD_EVENT_H
#define GD_EVENT_H

#include <stdint.h>
#include <sys/types.h>

// Raw CGEventType values (kept as plain ints so pure tests need no CoreGraphics).
enum {
    GD_EVT_NULL = 0,
    GD_EVT_LEFT_DOWN = 1,
    GD_EVT_LEFT_UP = 2,
    GD_EVT_RIGHT_DOWN = 3,
    GD_EVT_RIGHT_UP = 4,
    GD_EVT_MOUSE_MOVED = 5,
    GD_EVT_LEFT_DRAGGED = 6,
    GD_EVT_RIGHT_DRAGGED = 7,
    GD_EVT_KEY_DOWN = 10,
    GD_EVT_KEY_UP = 11,
    GD_EVT_FLAGS_CHANGED = 12,
    GD_EVT_SYSTEM_DEFINED = 14,
    GD_EVT_SCROLL_WHEEL = 22,
    GD_EVT_OTHER_DOWN = 25,
    GD_EVT_OTHER_UP = 26,
    GD_EVT_OTHER_DRAGGED = 27,
    GD_EVT_TAP_DISABLED_TIMEOUT = (int32_t)0xFFFFFFFEu,
    GD_EVT_TAP_DISABLED_USER_INPUT = (int32_t)0xFFFFFFFFu,
};

// Tap identifiers (same numbering as upstream SD_TAP_REFCON ids).
enum {
    GD_TAP_NONE = 0,
    GD_TAP_HID = 1,
    GD_TAP_SESSION = 2,
    GD_TAP_ANNOTATED = 3,
    GD_TAP_SESSION_TAIL = 4,
    GD_TAP_ANNOTATED_HEAD = 5,
};

enum {
    GD_SOURCE_STATE_PRIVATE = -1,
    GD_SOURCE_STATE_COMBINED = 0,
    GD_SOURCE_STATE_HID = 1,
};

// CGEvent private/public integer fields used by the relay classifier.
// f7 = mouse event number (normalized to 3 on passthrough), f40 = target PID
// (PostToPid), f41 = source PID, f42 = userData tunnel, f45 = source state ID,
// f51 = window number, f87 = IOHID registry ID, f91/f92 = window-under-pointer,
// f101 = private flags (bit 0x02 locks f42 on some releases).
typedef struct {
    int32_t type;
    int32_t tap_id;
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
    uint8_t is_pure_unicode;
    uint8_t is_ime_sender;
} gd_event_fields;

// Context supplied by the runtime tap/relay state. All fields are explicit so
// classification stays deterministic and unit-testable without TCC.
typedef struct {
    int backend_ready;               // VHID bridge/daemon ready (online)
    int vhid_buttons_active;         // VHID mouse buttons currently held
    int vhid_kbd_active;             // VHID keyboard/modifiers currently held
    int vhid_mouse_dev_known;        // learned/matched VHID mouse registry ID
    int vhid_kbd_dev_known;          // learned/matched VHID keyboard registry ID
    int is_vhid_mouse_dev;           // f87 matches VHID pointing registry ID
    int is_vhid_kbd_dev;             // f87 matches VHID keyboard registry ID
    int physical_non_vhid_event;     // f41==0 && f87!=0 && not a VHID device
    int foreground_pid;              // frontmost application PID (0 unknown)
    int frontmost_window_id;         // frontmost key window ID (0 unknown)
    int same_window_confirmed;       // PostToPid mouse target == foreground window
    int has_annotated_tap;           // annotated-session tap installed
    int macos_excludes_sysdef_annotated; // macOS 14+ SystemDefined policy
    int tap_generation_current;      // 0 => retired generation, pass untouched
    int whitelist_sender_ok;         // sender identity matched whitelist
    int carry_f42_active;            // f42 tunnel token currently live
    int64_t carry_f42;               // tunneled token value
    int noop_flags_changed;          // predicted mod state unchanged
    int zero_delta_scroll;           // helper scroll tick with no delta
} gd_classify_ctx;

// Decision returned by gd_classify_event().
typedef enum {
    GD_DECIDE_PASS_UNTOUCHED = 0, // leave event alone (physical/IME/retired gen)
    GD_DECIDE_PASS_NORMALIZE = 1, // passthrough; normalize at exit tap
    GD_DECIDE_DEFER = 2,          // non-exit tap: defer normalization to exit
    GD_DECIDE_RELAY = 3,          // consume and re-emit via Kernel VHID
    GD_DECIDE_TUNNEL_KEEP = 4,    // pass while preserving/stamping f42 tunnel
    GD_DECIDE_TUNNEL_STRIP = 5,   // exit tap: strip tunneled f42
    GD_DECIDE_PHYSICAL_TAKEOVER = 6, // physical mouse/Esc: ResetAll + pass
    GD_DECIDE_OFFLINE_FAILOPEN = 7,  // backend offline: never swallow, pass
    GD_DECIDE_HELPER_NOOP = 8,    // zero-delta scroll / no-op flags: normalize+pass
    GD_DECIDE_SAFETY_DENY = 9,    // SafetyGate hard refusal: never relay/deliver
} gd_decision;

// Human-readable rejection/classification reason (for tests/diagnostics).
typedef enum {
    GD_SHAPE_OK = 0,
    GD_SHAPE_UNSUPPORTED_TYPE,
    GD_SHAPE_RETIRED_GENERATION,
    GD_SHAPE_NON_WHITELISTED_SENDER,
    GD_SHAPE_PRE_SPOOFED_NO_SENDER,
    GD_SHAPE_IME,
    GD_SHAPE_SYSTEM_DEFINED,
    GD_SHAPE_DIRECTED_F40_KEYBOARD,
    GD_SHAPE_DIRECTED_F40_BACKGROUND_MOUSE,
    GD_SHAPE_DIRECTED_F51,
    GD_SHAPE_DIRECTED_F91,
    GD_SHAPE_DIRECTED_F92,
    GD_SHAPE_SAME_WINDOW_UNCONFIRMED,
    GD_SHAPE_UNICODE,
    GD_SHAPE_UNMAPPED_KEY,
    GD_SHAPE_OFFLINE,
    GD_SHAPE_HELPER_NOOP,
    GD_SHAPE_PHYSICAL_TAKEOVER,
    GD_SHAPE_TUNNEL,
    GD_SHAPE_PHYSICAL_DEVICE,
    GD_SHAPE_FORCE_LOCKED,
    GD_SHAPE_SAFETY_PASSWORD,
    GD_SHAPE_SAFETY_SECURE_FIELD,
    GD_SHAPE_SAFETY_SECURE_INPUT,
    GD_SHAPE_SAFETY_SCREEN_LOCKED,
    GD_SHAPE_SAFETY_HIGH_RISK,
    GD_SHAPE_SAFETY_UNCONFIRMED,
    GD_SHAPE_SAFETY_UNAVAILABLE,
} gd_shape_reason;

#endif // GD_EVENT_H
