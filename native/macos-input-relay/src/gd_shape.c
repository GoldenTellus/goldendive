// SPDX-License-Identifier: MIT
// gd_shape.c — Goldendive event-shape classifier (C-08 security boundary).
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/app/sd_event_tap.m:
// f41/f42/f45/f87 tunnel semantics, SystemDefined policy, IME bypass,
// background keyboard check, passthrough normalization and exit assertion.
// goldendive deltas: sender whitelist required (PID+start+SecCode/Team ID);
// no default f41>0 or pre-spoofed relay; directed fields checked on pointer
// events too; mouse PostToPid only foreground same-window.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "gd_input_filter.h"

static gd_decision classify_system_defined(const gd_event_fields *ev,
                                           const gd_classify_ctx *ctx,
                                           gd_shape_reason *reason) {
    *reason = GD_SHAPE_SYSTEM_DEFINED;
    // Non-HID-expressible; never relayed. On macOS 14+ AnnotatedSession excludes
    // type 14 so normalize at Session; otherwise normalize at the exit tap.
    if (ctx->macos_excludes_sysdef_annotated) {
        if (ev->tap_id == GD_TAP_HID) return GD_DECIDE_DEFER;
        if (ev->tap_id == GD_TAP_SESSION) return GD_DECIDE_PASS_NORMALIZE;
        return GD_DECIDE_PASS_UNTOUCHED; // excluded from annotated mask
    }
    if (ctx->has_annotated_tap && ev->tap_id != GD_TAP_ANNOTATED) {
        return GD_DECIDE_DEFER;
    }
    return GD_DECIDE_PASS_NORMALIZE;
}

static int is_physical_takeover(const gd_event_fields *ev,
                                const gd_classify_ctx *ctx) {
    if (!ctx->physical_non_vhid_event) return 0;
    if (gd_event_is_keyboard(ev->type)) {
        return ev->type == GD_EVT_KEY_DOWN && ev->keycode == 53 &&
               ctx->vhid_kbd_active && ctx->vhid_kbd_dev_known;
    }
    if (!ctx->vhid_buttons_active || !ctx->vhid_mouse_dev_known) return 0;
    switch (ev->type) {
        case GD_EVT_LEFT_DOWN: case GD_EVT_LEFT_UP:
        case GD_EVT_RIGHT_DOWN: case GD_EVT_RIGHT_UP:
        case GD_EVT_OTHER_DOWN: case GD_EVT_OTHER_UP:
            return 1;
        default:
            return 0;
    }
}

static gd_decision classify_tunnel(const gd_event_fields *ev,
                                   const gd_classify_ctx *ctx,
                                   int is_vhid_dev,
                                   gd_shape_reason *reason) {
    *reason = GD_SHAPE_TUNNEL;
    int matches = ctx->carry_f42_active && ev->f42 != 0 &&
                  ev->f42 == ctx->carry_f42;
    if (!is_vhid_dev && !matches) return GD_DECIDE_PASS_UNTOUCHED;
    if (ev->tap_id == GD_TAP_SESSION_TAIL) return GD_DECIDE_TUNNEL_STRIP;
    int exit_tap = gd_is_exit_tap(ev->type, ev->tap_id, ctx->has_annotated_tap,
                                  ctx->macos_excludes_sysdef_annotated);
    return exit_tap ? GD_DECIDE_TUNNEL_STRIP : GD_DECIDE_TUNNEL_KEEP;
}

static gd_decision classify_directed(const gd_event_fields *ev,
                                     const gd_classify_ctx *ctx,
                                     int kbd, int ptr,
                                     gd_shape_reason *reason) {
    if (ev->f40 != 0) {
        if (kbd) {
            // All PostToPid keyboard events stay native passthrough (C-03/C-08).
            *reason = GD_SHAPE_DIRECTED_F40_KEYBOARD;
            return GD_DECIDE_PASS_NORMALIZE;
        }
        if (ev->f51 != 0) {
            *reason = GD_SHAPE_DIRECTED_F51;
            return GD_DECIDE_PASS_NORMALIZE;
        }
        if (!ptr) {
            *reason = GD_SHAPE_UNSUPPORTED_TYPE;
            return GD_DECIDE_PASS_NORMALIZE;
        }
        if (ctx->foreground_pid <= 0 || ev->f40 != (int64_t)ctx->foreground_pid) {
            *reason = GD_SHAPE_DIRECTED_F40_BACKGROUND_MOUSE;
            return GD_DECIDE_PASS_NORMALIZE;
        }
        if (!ctx->same_window_confirmed) {
            *reason = GD_SHAPE_SAME_WINDOW_UNCONFIRMED;
            return GD_DECIDE_PASS_NORMALIZE;
        }
        // Foreground same-window PostToPid mouse/scroll may use HID.
        return GD_DECIDE_RELAY;
    }
    if (ev->f51 != 0) {
        *reason = GD_SHAPE_DIRECTED_F51;
        return GD_DECIDE_PASS_NORMALIZE;
    }
    if (ev->f91 != 0) {
        *reason = GD_SHAPE_DIRECTED_F91;
        return GD_DECIDE_PASS_NORMALIZE;
    }
    if (ev->f92 != 0) {
        *reason = GD_SHAPE_DIRECTED_F92;
        return GD_DECIDE_PASS_NORMALIZE;
    }
    return GD_DECIDE_RELAY;
}

gd_decision gd_classify_event(const gd_event_fields *ev,
                              const gd_classify_ctx *ctx,
                              gd_shape_reason *out_reason) {
    gd_shape_reason reason = GD_SHAPE_OK;
    if (!ev || !ctx) {
        if (out_reason) *out_reason = GD_SHAPE_UNSUPPORTED_TYPE;
        return GD_DECIDE_PASS_UNTOUCHED;
    }
    const int32_t type = ev->type;
    const int kbd = gd_event_is_keyboard(type);
    const int ptr = gd_event_is_pointer(type);

    if (type == GD_EVT_TAP_DISABLED_TIMEOUT ||
        type == GD_EVT_TAP_DISABLED_USER_INPUT) {
        if (out_reason) *out_reason = GD_SHAPE_UNSUPPORTED_TYPE;
        return GD_DECIDE_PASS_UNTOUCHED;
    }
    if (!ctx->tap_generation_current) {
        if (out_reason) *out_reason = GD_SHAPE_RETIRED_GENERATION;
        return GD_DECIDE_PASS_UNTOUCHED;
    }
    // IME bypass precedes SystemDefined (upstream IME modifier/replacement events
    // must pass untouched and never stick virtual modifiers).
    if (ev->f41 > 0 && ev->is_ime_sender) {
        if (out_reason) *out_reason = GD_SHAPE_IME;
        return GD_DECIDE_PASS_UNTOUCHED;
    }
    if (gd_event_is_system_defined(type)) {
        gd_decision d = classify_system_defined(ev, ctx, &reason);
        if (out_reason) *out_reason = reason;
        return d;
    }

    // Physical fast path: f41==0 && f87!=0 && f42==0 && f45==1.
    if (ev->f41 == 0 && ev->f87 != 0 && ev->f42 == 0 && ev->f45 == 1) {
        int is_vhid = kbd ? ctx->is_vhid_kbd_dev : ctx->is_vhid_mouse_dev;
        if (!is_vhid && is_physical_takeover(ev, ctx)) {
            if (out_reason) *out_reason = GD_SHAPE_PHYSICAL_TAKEOVER;
            return GD_DECIDE_PHYSICAL_TAKEOVER;
        }
        if (is_vhid && ctx->carry_f42_active && ctx->carry_f42 != 0) {
            gd_decision d = (ev->tap_id == GD_TAP_SESSION_TAIL)
                                ? GD_DECIDE_TUNNEL_STRIP
                                : GD_DECIDE_TUNNEL_KEEP;
            if (out_reason) *out_reason = GD_SHAPE_TUNNEL;
            return d;
        }
        if (out_reason) *out_reason = GD_SHAPE_PHYSICAL_DEVICE;
        return GD_DECIDE_PASS_UNTOUCHED;
    }

    // Future macOS resilience: VHID-origin event with f45 != 1 -> normalize f45=1.
    if (ev->f41 == 0 && ev->f87 != 0 && ev->f42 == 0 && ev->f45 != 1) {
        int is_vhid = kbd ? ctx->is_vhid_kbd_dev : ctx->is_vhid_mouse_dev;
        if (is_vhid) {
            if (out_reason) *out_reason = GD_SHAPE_TUNNEL;
            return GD_DECIDE_TUNNEL_KEEP;
        }
        if (out_reason) *out_reason = GD_SHAPE_PHYSICAL_DEVICE;
        return GD_DECIDE_PASS_UNTOUCHED;
    }

    // f42 tunnel: tagged VHID-origin/stamped event travels through HID + Session
    // and is stripped only at the exit tap (SessionTail for move split).
    if (ev->f87 != 0 && ev->f42 != 0 && ev->f45 == 1) {
        int is_vhid = kbd ? ctx->is_vhid_kbd_dev : ctx->is_vhid_mouse_dev;
        gd_decision d = classify_tunnel(ev, ctx, is_vhid, &reason);
        if (out_reason) *out_reason = reason;
        return d;
    }

    // f41==0 with f87==0 is a pre-spoofed event. Upstream relayed it by default;
    // goldendive requires a verified sender, so it always passes through.
    if (ev->f41 == 0) {
        if (ev->f87 == 0) {
            if (out_reason) *out_reason = GD_SHAPE_PRE_SPOOFED_NO_SENDER;
            return GD_DECIDE_PASS_NORMALIZE;
        }
        if (out_reason) *out_reason = GD_SHAPE_PHYSICAL_DEVICE;
        return GD_DECIDE_PASS_UNTOUCHED;
    }

    // Synthetic sender (f41 > 0): fail-open when the VHID backend is offline.
    if (!ctx->backend_ready) {
        if (out_reason) *out_reason = GD_SHAPE_OFFLINE;
        return GD_DECIDE_OFFLINE_FAILOPEN;
    }
    if (!ctx->whitelist_sender_ok) {
        if (out_reason) *out_reason = GD_SHAPE_NON_WHITELISTED_SENDER;
        return GD_DECIDE_PASS_NORMALIZE;
    }
    if (!kbd && !ptr) {
        if (out_reason) *out_reason = GD_SHAPE_UNSUPPORTED_TYPE;
        return GD_DECIDE_PASS_NORMALIZE;
    }
    if (ev->is_pure_unicode) {
        if (out_reason) *out_reason = GD_SHAPE_UNICODE;
        return GD_DECIDE_PASS_NORMALIZE;
    }
    if ((type == GD_EVT_KEY_DOWN || type == GD_EVT_KEY_UP) &&
        gd_keycode_to_hid_usage(ev->keycode) == 0 &&
        gd_keycode_to_modifier_bit(ev->keycode) == 0) {
        if (out_reason) *out_reason = GD_SHAPE_UNMAPPED_KEY;
        return GD_DECIDE_PASS_NORMALIZE;
    }
    if (type == GD_EVT_FLAGS_CHANGED && ctx->noop_flags_changed) {
        if (out_reason) *out_reason = GD_SHAPE_HELPER_NOOP;
        return GD_DECIDE_HELPER_NOOP;
    }
    if (type == GD_EVT_SCROLL_WHEEL && ctx->zero_delta_scroll) {
        if (out_reason) *out_reason = GD_SHAPE_HELPER_NOOP;
        return GD_DECIDE_HELPER_NOOP;
    }

    gd_shape_reason directed_reason = GD_SHAPE_OK;
    gd_decision directed = classify_directed(ev, ctx, kbd, ptr, &directed_reason);
    if (directed != GD_DECIDE_RELAY) {
        if (out_reason) *out_reason = directed_reason;
        return directed;
    }
    if (out_reason) *out_reason = GD_SHAPE_OK;
    return GD_DECIDE_RELAY;
}
