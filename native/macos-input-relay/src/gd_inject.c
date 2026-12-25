// SPDX-License-Identifier: MIT
// gd_inject.c — Public CGEvent/SystemDefined injection paths + dispatch.

#include "gd_inject_internal.h"
#include "gd_event.h"
#include "gd_event_tap.h"
#include "gd_input_filter.h"

#include <stdio.h>
#include <string.h>
#include <unistd.h>

#ifndef kCGEventSystemDefined
#define kCGEventSystemDefined ((CGEventType)14)
#endif

void gd_inject_spec_init(gd_inject_spec *s) {
    if (s) memset(s, 0, sizeof(*s));
}

void gd_inject_result_init(gd_inject_result *r) {
    if (!r) return;
    memset(r, 0, sizeof(*r));
    snprintf(r->status, sizeof(r->status), "error");
}

void gd_inj_set_error(gd_inject_result *r, const char *status, const char *detail) {
    if (!r) return;
    r->ok = 0;
    snprintf(r->status, sizeof(r->status), "%s", status ? status : "error");
    if (detail) snprintf(r->detail, sizeof(r->detail), "%s", detail);
}

void gd_inj_set_unavailable(gd_inject_result *r, const char *detail) {
    if (!r) return;
    r->ok = 0;
    r->available = 0;
    snprintf(r->status, sizeof(r->status), "unavailable");
    if (detail) snprintf(r->detail, sizeof(r->detail), "%s", detail);
}

const char *gd_inject_path_name(gd_inject_path p) {
    switch (p) {
        case GD_INJ_HID: return "cgevent.hid";
        case GD_INJ_SESSION: return "cgevent.session";
        case GD_INJ_ANNOTATED: return "cgevent.annotated";
        case GD_INJ_POSTPID: return "cgevent.postToPid";
        case GD_INJ_VHID_KEY: return "vhid.keyboard";
        case GD_INJ_VHID_POINT: return "vhid.pointing";
        case GD_INJ_SKYLIGHT_KEY: return "skylight.keyboard";
        case GD_INJ_SKYLIGHT_MOUSE: return "skylight.mouse";
        case GD_INJ_SKYLIGHT_SCROLL: return "skylight.scroll";
        case GD_INJ_SLPS: return "slps.record";
        case GD_INJ_SYSTEM_DEFINED: return "cgevent.systemDefined";
        case GD_INJ_IME_NOTE: return "ime.note";
        default: return "unknown";
    }
}

CGEventSourceRef gd_inj_source(int kind) {
    switch (kind) {
        case GD_SRC_HID: return CGEventSourceCreate(kCGEventSourceStateHIDSystemState);
        case GD_SRC_COMBINED: return CGEventSourceCreate(kCGEventSourceStateCombinedSessionState);
        case GD_SRC_PRIVATE: return CGEventSourceCreate(kCGEventSourceStatePrivate);
        default: return NULL;
    }
}

void gd_inj_apply_fields(CGEventRef ev, const gd_inject_spec *s) {
    if (!ev || !s || !s->apply_fields) return;
    CGEventSetIntegerValueField(ev, 40, s->set_f40);
    CGEventSetIntegerValueField(ev, 41, s->set_f41);
    CGEventSetIntegerValueField(ev, 42, s->set_f42);
    CGEventSetIntegerValueField(ev, 45, s->set_f45);
    CGEventSetIntegerValueField(ev, 51, s->set_f51);
    CGEventSetIntegerValueField(ev, 87, s->set_f87);
    CGEventSetIntegerValueField(ev, 91, s->set_f91);
    CGEventSetIntegerValueField(ev, 92, s->set_f92);
    if (s->apply_f101) CGEventSetIntegerValueField(ev, 101, s->set_f101);
}

CGEventRef gd_inj_make_key(const gd_inject_spec *s, int down) {
    CGEventSourceRef src = gd_inj_source(s->source_kind);
    CGEventRef ev = CGEventCreateKeyboardEvent(src, s->keycode, down ? true : false);
    if (src) CFRelease(src);
    if (!ev) return NULL;
    if (s->event_type == GD_EVT_FLAGS_CHANGED) {
        CGEventSetType(ev, kCGEventFlagsChanged);
    }
    CGEventSetFlags(ev, s->cg_flags);
    gd_inj_apply_fields(ev, s);
    return ev;
}

CGEventRef gd_inj_make_mouse(const gd_inject_spec *s, int32_t type) {
    CGEventSourceRef src = gd_inj_source(s->source_kind);
    CGMouseButton btn = kCGMouseButtonLeft;
    if (s->mouse_button == 1) btn = kCGMouseButtonRight;
    else if (s->mouse_button == 2) btn = kCGMouseButtonCenter;
    CGEventRef ev = CGEventCreateMouseEvent(src, (CGEventType)type,
                                            CGPointMake(s->x, s->y), btn);
    if (src) CFRelease(src);
    if (!ev) return NULL;
    if (s->click_count > 0) {
        CGEventSetIntegerValueField(ev, kCGMouseEventClickState, s->click_count);
    }
    if (s->cg_flags) CGEventSetFlags(ev, s->cg_flags);
    gd_inj_apply_fields(ev, s);
    return ev;
}

CGEventRef gd_inj_make_scroll(const gd_inject_spec *s) {
    CGEventSourceRef src = gd_inj_source(s->source_kind);
    CGScrollEventUnit unit = s->scroll_pixel ? kCGScrollEventUnitPixel : kCGScrollEventUnitLine;
    CGEventRef ev = CGEventCreateScrollWheelEvent(src, unit, 2,
                                                  s->scroll_dy, s->scroll_dx);
    if (src) CFRelease(src);
    if (!ev) return NULL;
    if (s->has_point) CGEventSetLocation(ev, CGPointMake(s->x, s->y));
    gd_inj_apply_fields(ev, s);
    return ev;
}

int gd_inj_post(const gd_inject_spec *s, CGEventRef ev, int post_location) {
    if (!ev) return -1;
    switch (post_location) {
        case GD_POST_HID: CGEventPost(kCGHIDEventTap, ev); return 0;
        case GD_POST_SESSION: CGEventPost(kCGSessionEventTap, ev); return 0;
        case GD_POST_ANNOTATED: CGEventPost(kCGAnnotatedSessionEventTap, ev); return 0;
        case GD_POST_PID:
            if (s->target_pid <= 0) return -1;
            CGEventPostToPid(s->target_pid, ev);
            return 0;
        default: return -1;
    }
}

static int is_mouse_type(int32_t t) {
    return gd_event_is_pointer_move_or_button(t) || t == GD_EVT_SCROLL_WHEEL;
}

static int run_system_defined(const gd_inject_spec *s, gd_inject_result *r) {
    if (!gd_post_access_preflight()) {
        gd_inj_set_error(r, "error", "post_access_missing");
        return 0;
    }
    CGEventSourceRef src = gd_inj_source(s->source_kind);
    CGEventRef ev = CGEventCreate(src);
    if (src) CFRelease(src);
    if (!ev) {
        gd_inj_set_error(r, "error", "event_create_failed");
        return 0;
    }
    CGEventSetType(ev, kCGEventSystemDefined);
    gd_inj_apply_fields(ev, s);
    int rc = gd_inj_post(s, ev, s->post_location);
    CFRelease(ev);
    if (rc != 0) {
        gd_inj_set_error(r, "error", "post_failed");
        return 0;
    }
    r->ok = 1;
    r->available = 1;
    snprintf(r->status, sizeof(r->status), "ok");
    return 1;
}

static int run_cgevent_request(const gd_inject_spec *s, gd_inject_result *r,
                               CGEventRef ev) {
    if (!gd_post_access_preflight()) {
        gd_inj_set_error(r, "error", "post_access_missing");
        if (ev) CFRelease(ev);
        return 0;
    }
    if (!ev) {
        gd_inj_set_error(r, "error", "event_create_failed");
        return 0;
    }
    int rc = gd_inj_post(s, ev, s->post_location);
    CFRelease(ev);
    if (rc != 0) {
        gd_inj_set_error(r, "error", "post_failed");
        return 0;
    }
    r->ok = 1;
    r->available = 1;
    snprintf(r->status, sizeof(r->status), "ok");
    return 1;
}

static int run_cgevent(const gd_inject_spec *s, gd_inject_result *r) {
    if (s->event_type == GD_EVT_SYSTEM_DEFINED) return run_system_defined(s, r);
    if (s->event_type == GD_EVT_SCROLL_WHEEL) {
        return run_cgevent_request(s, r, gd_inj_make_scroll(s));
    }
    if (is_mouse_type(s->event_type)) {
        return run_cgevent_request(s, r, gd_inj_make_mouse(s, s->event_type));
    }
    // Keyboard tap (KeyDown/KeyUp/FlagsChanged), optionally one direction.
    if (!gd_post_access_preflight()) {
        gd_inj_set_error(r, "error", "post_access_missing");
        return 0;
    }
    int is_flags = (s->event_type == GD_EVT_FLAGS_CHANGED);
    if (s->key_down_only || is_flags) {
        CGEventRef ev = gd_inj_make_key(s, 0);
        int rc = gd_inj_post(s, ev, s->post_location);
        if (ev) CFRelease(ev);
        if (rc != 0) { gd_inj_set_error(r, "error", "post_failed"); return 0; }
    } else if (s->key_up_only) {
        CGEventRef ev = gd_inj_make_key(s, 1);
        int rc = gd_inj_post(s, ev, s->post_location);
        if (ev) CFRelease(ev);
        if (rc != 0) { gd_inj_set_error(r, "error", "post_failed"); return 0; }
    } else {
        CGEventRef dn = gd_inj_make_key(s, 1);
        int rc = gd_inj_post(s, dn, s->post_location);
        if (dn) CFRelease(dn);
        usleep(15000);
        CGEventRef up = gd_inj_make_key(s, 0);
        int rc2 = gd_inj_post(s, up, s->post_location);
        if (up) CFRelease(up);
        if (rc != 0 || rc2 != 0) { gd_inj_set_error(r, "error", "post_failed"); return 0; }
    }
    r->ok = 1;
    r->available = 1;
    snprintf(r->status, sizeof(r->status), "ok");
    return 1;
}

int gd_inject_once(const gd_inject_spec *s, gd_inject_result *out) {
    gd_inject_result local;
    gd_inject_result_init(&local);
    if (!s) {
        gd_inj_set_error(&local, "error", "null_spec");
        if (out) *out = local;
        return 0;
    }
    gd_inject_spec spec = *s;
    switch (spec.path) {
        case GD_INJ_HID:
        case GD_INJ_SESSION:
        case GD_INJ_ANNOTATED:
        case GD_INJ_POSTPID:
            spec.post_location = (spec.path == GD_INJ_HID) ? GD_POST_HID
                : (spec.path == GD_INJ_SESSION) ? GD_POST_SESSION
                : (spec.path == GD_INJ_ANNOTATED) ? GD_POST_ANNOTATED : GD_POST_PID;
            run_cgevent(&spec, &local);
            break;
        case GD_INJ_SYSTEM_DEFINED:
            run_system_defined(&spec, &local);
            break;
        case GD_INJ_VHID_KEY:
        case GD_INJ_VHID_POINT:
            gd_inj_run_vhid(&spec, &local);
            break;
        case GD_INJ_SKYLIGHT_KEY:
        case GD_INJ_SKYLIGHT_MOUSE:
        case GD_INJ_SKYLIGHT_SCROLL:
            gd_inj_run_skylight(&spec, &local);
            break;
        case GD_INJ_SLPS:
            gd_inj_run_slps(&spec, &local);
            break;
        case GD_INJ_IME_NOTE:
            gd_inj_set_error(&local, "skipped",
                             "IME injection requires an IME sender process; not synthesized");
            break;
        default:
            gd_inj_set_error(&local, "error", "unknown_path");
            break;
    }
    if (out) *out = local;
    return local.ok;
}
