// SPDX-License-Identifier: MIT
// gd_input_filter.c — Sender whitelist, IME path filter, exit assertions.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/common/sd_input_filter.h and
// src/app/sd_event_tap.m. Modifications Copyright (c) 2026 goldendive contributors.

#include "gd_input_filter.h"

#include <string.h>

static int is_ime_prefix(const char *path, const char *prefix) {
    size_t plen = strlen(prefix);
    if (strncmp(path, prefix, plen) != 0) return 0;
    return path[plen] != '\0';
}

int gd_is_input_method_path(const char *path) {
    if (!path || path[0] == '\0') return 0;
    if (strstr(path, "/../") != NULL) return 0;
    size_t len = strlen(path);
    if (len >= 3 && strcmp(path + len - 3, "/..") == 0) return 0;

    if (is_ime_prefix(path, "/Library/Input Methods/")) return 1;
    if (is_ime_prefix(path, "/System/Library/Input Methods/")) return 1;
    if (strncmp(path, "/Users/", 7) == 0) {
        const char *slash = strchr(path + 7, '/');
        if (slash && slash > path + 7 &&
            is_ime_prefix(slash, "/Library/Input Methods/")) {
            return 1;
        }
    }
    return 0;
}

int gd_event_is_keyboard(int32_t type) {
    return type == GD_EVT_KEY_DOWN || type == GD_EVT_KEY_UP ||
           type == GD_EVT_FLAGS_CHANGED;
}

int gd_event_is_pointer_move_or_button(int32_t type) {
    switch (type) {
        case GD_EVT_MOUSE_MOVED:
        case GD_EVT_LEFT_DOWN:
        case GD_EVT_LEFT_UP:
        case GD_EVT_RIGHT_DOWN:
        case GD_EVT_RIGHT_UP:
        case GD_EVT_OTHER_DOWN:
        case GD_EVT_OTHER_UP:
        case GD_EVT_LEFT_DRAGGED:
        case GD_EVT_RIGHT_DRAGGED:
        case GD_EVT_OTHER_DRAGGED:
            return 1;
        default:
            return 0;
    }
}

int gd_event_is_pointer(int32_t type) {
    return gd_event_is_pointer_move_or_button(type) || type == GD_EVT_SCROLL_WHEEL;
}

int gd_event_is_system_defined(int32_t type) {
    return type == GD_EVT_SYSTEM_DEFINED;
}

const char *gd_event_type_name(int32_t type) {
    switch (type) {
        case GD_EVT_LEFT_DOWN: return "LeftMouseDown";
        case GD_EVT_LEFT_UP: return "LeftMouseUp";
        case GD_EVT_RIGHT_DOWN: return "RightMouseDown";
        case GD_EVT_RIGHT_UP: return "RightMouseUp";
        case GD_EVT_MOUSE_MOVED: return "MouseMoved";
        case GD_EVT_LEFT_DRAGGED: return "LeftMouseDragged";
        case GD_EVT_RIGHT_DRAGGED: return "RightMouseDragged";
        case GD_EVT_KEY_DOWN: return "KeyDown";
        case GD_EVT_KEY_UP: return "KeyUp";
        case GD_EVT_FLAGS_CHANGED: return "FlagsChanged";
        case GD_EVT_SYSTEM_DEFINED: return "SystemDefined";
        case GD_EVT_SCROLL_WHEEL: return "ScrollWheel";
        case GD_EVT_OTHER_DOWN: return "OtherMouseDown";
        case GD_EVT_OTHER_UP: return "OtherMouseUp";
        case GD_EVT_OTHER_DRAGGED: return "OtherMouseDragged";
        default: return "Other";
    }
}

const char *gd_decision_name(gd_decision d) {
    switch (d) {
        case GD_DECIDE_PASS_UNTOUCHED: return "pass_untouched";
        case GD_DECIDE_PASS_NORMALIZE: return "pass_normalize";
        case GD_DECIDE_DEFER: return "defer";
        case GD_DECIDE_RELAY: return "relay";
        case GD_DECIDE_TUNNEL_KEEP: return "tunnel_keep";
        case GD_DECIDE_TUNNEL_STRIP: return "tunnel_strip";
        case GD_DECIDE_PHYSICAL_TAKEOVER: return "physical_takeover";
        case GD_DECIDE_OFFLINE_FAILOPEN: return "offline_failopen";
        case GD_DECIDE_HELPER_NOOP: return "helper_noop";
        case GD_DECIDE_SAFETY_DENY: return "safety_deny";
        default: return "unknown";
    }
}

const char *gd_shape_reason_name(gd_shape_reason r) {
    switch (r) {
        case GD_SHAPE_OK: return "ok";
        case GD_SHAPE_UNSUPPORTED_TYPE: return "unsupported_type";
        case GD_SHAPE_RETIRED_GENERATION: return "retired_generation";
        case GD_SHAPE_NON_WHITELISTED_SENDER: return "non_whitelisted_sender";
        case GD_SHAPE_PRE_SPOOFED_NO_SENDER: return "pre_spoofed_no_sender";
        case GD_SHAPE_IME: return "ime";
        case GD_SHAPE_SYSTEM_DEFINED: return "system_defined";
        case GD_SHAPE_DIRECTED_F40_KEYBOARD: return "directed_f40_keyboard";
        case GD_SHAPE_DIRECTED_F40_BACKGROUND_MOUSE: return "directed_f40_background_mouse";
        case GD_SHAPE_DIRECTED_F51: return "directed_f51";
        case GD_SHAPE_DIRECTED_F91: return "directed_f91";
        case GD_SHAPE_DIRECTED_F92: return "directed_f92";
        case GD_SHAPE_SAME_WINDOW_UNCONFIRMED: return "same_window_unconfirmed";
        case GD_SHAPE_UNICODE: return "unicode";
        case GD_SHAPE_UNMAPPED_KEY: return "unmapped_key";
        case GD_SHAPE_OFFLINE: return "offline";
        case GD_SHAPE_HELPER_NOOP: return "helper_noop";
        case GD_SHAPE_PHYSICAL_TAKEOVER: return "physical_takeover";
        case GD_SHAPE_TUNNEL: return "tunnel";
        case GD_SHAPE_PHYSICAL_DEVICE: return "physical_device";
        case GD_SHAPE_FORCE_LOCKED: return "force_locked";
        case GD_SHAPE_SAFETY_PASSWORD: return "safety_password";
        case GD_SHAPE_SAFETY_SECURE_FIELD: return "safety_secure_field";
        case GD_SHAPE_SAFETY_SECURE_INPUT: return "safety_secure_input";
        case GD_SHAPE_SAFETY_SCREEN_LOCKED: return "safety_screen_locked";
        case GD_SHAPE_SAFETY_HIGH_RISK: return "safety_high_risk";
        case GD_SHAPE_SAFETY_UNCONFIRMED: return "safety_unconfirmed";
        case GD_SHAPE_SAFETY_UNAVAILABLE: return "safety_unavailable";
        default: return "unknown";
    }
}

int gd_sender_identity_valid(const gd_sender_identity *id) {
    if (!id) return 0;
    if (id->pid <= 0) return 0;
    if (id->start_sec == 0) return 0;
    if (id->identifier[0] == '\0') return 0;
    if (strnlen(id->identifier, GD_SENDER_ID_MAX) >= GD_SENDER_ID_MAX) return 0;
    if (strnlen(id->team_id, GD_SENDER_TEAM_MAX) >= GD_SENDER_TEAM_MAX) return 0;
    return 1;
}

void gd_whitelist_init(gd_sender_whitelist *wl, int systemwide_opt_in) {
    if (!wl) return;
    memset(wl, 0, sizeof(*wl));
    wl->systemwide_opt_in = systemwide_opt_in ? 1 : 0;
}

int gd_whitelist_add(gd_sender_whitelist *wl, const gd_sender_identity *id) {
    if (!wl || !gd_sender_identity_valid(id)) return -1;
    if (wl->count >= GD_WHITELIST_CAP) return -1;
    if ((id->identity_flags & GD_IDENTITY_FLAG_ADHOC) &&
        (id->team_id[0] != '\0')) {
        return -1; // inconsistent identity: ad-hoc builds have no Team ID
    }
    wl->entries[wl->count++] = *id;
    return 0;
}

static int match_entry(const gd_sender_identity *expect,
                       const gd_sender_identity *cand) {
    if (!gd_sender_identity_valid(expect) || !gd_sender_identity_valid(cand)) return 0;
    if (expect->pid != cand->pid) return 0;
    if (expect->start_sec != cand->start_sec) return 0;
    if (expect->start_usec != cand->start_usec) return 0;
    if (strcmp(expect->identifier, cand->identifier) != 0) return 0;

    // `expect` carries the policy knobs in its high flag bits; the caller adds
    // entries whose flags include require bits. Candidate flags are identity facts.
    int require_team = (expect->identity_flags & GD_SENDER_REQUIRE_TEAM_ID) != 0;
    int require_sig  = (expect->identity_flags & GD_SENDER_REQUIRE_VALID_SIGNATURE) != 0;
    if (require_team) {
        if (expect->team_id[0] == '\0' || cand->team_id[0] == '\0') return 0;
        if (strcmp(expect->team_id, cand->team_id) != 0) return 0;
    }
    if (require_sig) {
        if ((cand->identity_flags & GD_IDENTITY_FLAG_VALID_SIGNATURE) == 0) return 0;
    }
    return 1;
}

int gd_whitelist_matches(const gd_sender_whitelist *wl, const gd_sender_identity *candidate) {
    if (!wl || !candidate) return 0;
    for (int i = 0; i < wl->count; i++) {
        if (match_entry(&wl->entries[i], candidate)) return 1;
    }
    return 0;
}

int gd_is_exit_tap(int32_t type, int32_t tap_id, int has_annotated_tap,
                   int macos_excludes_sysdef_annotated) {
    if (type == GD_EVT_SYSTEM_DEFINED && macos_excludes_sysdef_annotated) {
        return tap_id == GD_TAP_SESSION;
    }
    if (!has_annotated_tap) return tap_id == GD_TAP_SESSION;
    return tap_id == GD_TAP_ANNOTATED;
}

int gd_exit_invariant_ok(const gd_event_fields *ev) {
    if (!ev) return 0;
    return ev->f41 == 0 && ev->f87 != 0 && ev->f42 == 0 && ev->f45 == 1;
}

int gd_exit_normalize(gd_event_fields *ev, int64_t learned_keyboard_dev,
                      int64_t learned_mouse_dev) {
    if (!ev) return 0;
    int changed = 0;
    if (ev->f42 != 0) { ev->f42 = 0; changed = 1; }
    if (ev->f41 != 0) { ev->f41 = 0; changed = 1; }
    if (ev->f45 != 1) { ev->f45 = 1; changed = 1; }
    int64_t dev = gd_event_is_keyboard(ev->type) ? learned_keyboard_dev
                                                 : learned_mouse_dev;
    if (ev->f87 != dev) { ev->f87 = dev; changed = 1; }
    if (gd_event_is_pointer_move_or_button(ev->type) && ev->f7 != 3) {
        ev->f7 = 3;
        changed = 1;
    }
    return changed;
}

void gd_event_fields_init(gd_event_fields *ev, int32_t type) {
    if (!ev) return;
    memset(ev, 0, sizeof(*ev));
    ev->type = type;
    ev->f45 = 1;
}

void gd_classify_ctx_init(gd_classify_ctx *ctx) {
    if (!ctx) return;
    memset(ctx, 0, sizeof(*ctx));
    ctx->backend_ready = 1;
    ctx->has_annotated_tap = 1;
    ctx->macos_excludes_sysdef_annotated = 1;
    ctx->tap_generation_current = 1;
}
