// SPDX-License-Identifier: MIT
// gd_event_extract.c — CGEvent field extraction/application (no Unicode reads).

#include "gd_event_extract.h"

#include <string.h>

static int is_kbd_type(int32_t t) {
    return t == GD_EVT_KEY_DOWN || t == GD_EVT_KEY_UP ||
           t == GD_EVT_FLAGS_CHANGED;
}

static int is_ptr_type(int32_t t) {
    return gd_event_is_pointer(t);
}

void gd_event_from_cg(int32_t tap_id, uint64_t generation, CGEventType type,
                      CGEventRef ev, uint64_t now_usec, gd_active_event *out) {
    if (!out) return;
    memset(out, 0, sizeof(*out));
    out->type = (int32_t)type;
    out->tap_id = tap_id;
    out->generation = generation;
    out->timestamp_usec = now_usec;
    out->f45 = 1;
    if (!ev) return;
    out->f7 = CGEventGetIntegerValueField(ev, 7);
    out->f40 = CGEventGetIntegerValueField(ev, kCGEventTargetUnixProcessID);
    out->f41 = CGEventGetIntegerValueField(ev, kCGEventSourceUnixProcessID);
    out->f42 = CGEventGetIntegerValueField(ev, kCGEventSourceUserData);
    out->f45 = CGEventGetIntegerValueField(ev, kCGEventSourceStateID);
    out->f51 = CGEventGetIntegerValueField(ev, 51);
    out->f87 = CGEventGetIntegerValueField(ev, 87);
    out->f91 =
        CGEventGetIntegerValueField(ev, kCGMouseEventWindowUnderMousePointer);
    out->f92 = CGEventGetIntegerValueField(
        ev, kCGMouseEventWindowUnderMousePointerThatCanHandleThisEvent);
    out->f101 = CGEventGetIntegerValueField(ev, 101);
    out->cg_flags = (uint64_t)CGEventGetFlags(ev);
    if (is_kbd_type(out->type)) {
        out->keycode =
            (uint16_t)CGEventGetIntegerValueField(ev, kCGKeyboardEventKeycode);
    }
    if (is_ptr_type(out->type)) {
        CGPoint pt = CGEventGetLocation(ev);
        out->x = pt.x;
        out->y = pt.y;
    }
    if (out->type == GD_EVT_SCROLL_WHEEL) {
        out->scroll_dy =
            CGEventGetIntegerValueField(ev, kCGScrollWheelEventDeltaAxis1);
        out->scroll_dx =
            CGEventGetIntegerValueField(ev, kCGScrollWheelEventDeltaAxis2);
    }
}

void gd_event_apply_to_cg(const gd_active_result *res, CGEventRef ev) {
    if (!res || !ev || !res->normalized) return;
    const gd_event_fields *f = &res->out_fields;
    CGEventSetIntegerValueField(ev, 7, f->f7);
    CGEventSetIntegerValueField(ev, kCGEventTargetUnixProcessID, f->f40);
    CGEventSetIntegerValueField(ev, kCGEventSourceUnixProcessID, f->f41);
    CGEventSetIntegerValueField(ev, kCGEventSourceUserData, f->f42);
    CGEventSetIntegerValueField(ev, kCGEventSourceStateID, f->f45);
    CGEventSetIntegerValueField(ev, 51, f->f51);
    CGEventSetIntegerValueField(ev, 87, f->f87);
    CGEventSetIntegerValueField(ev, 91, f->f91);
    CGEventSetIntegerValueField(ev, 92, f->f92);
    CGEventSetIntegerValueField(ev, 101, f->f101);
}
