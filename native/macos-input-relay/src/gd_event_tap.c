// SPDX-License-Identifier: MIT
// gd_event_tap.c — Listen-only HID/Session/Annotated taps + privacy-safe record.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/app/sd_event_tap.m tap
// creation, disabled re-enable and event field extraction.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "gd_event_tap.h"
#include "gd_event.h"
#include "gd_hid_keymap.h"
#include "gd_tap_order.h"

#include <CoreFoundation/CoreFoundation.h>
#include <CoreGraphics/CoreGraphics.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#ifndef kCGEventSystemDefined
#define kCGEventSystemDefined ((CGEventType)14)
#endif

typedef struct {
    gd_listen_taps *owner;
    int32_t tap_id;
    CFMachPortRef port;
} gd_tap_slot;

struct gd_listen_taps {
    gd_tap_slot slots[3];
    CFRunLoopSourceRef sources[3];
    CFRunLoopRef runloop;
    unsigned created_mask;
    volatile int stop;
    gd_listen_event_cb cb;
    void *user;
    uint64_t seq;
    uint64_t disabled_count;
    gd_own_tap_registry own_registry;
};

static uint64_t now_usec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000ULL + (uint64_t)(ts.tv_nsec / 1000);
}

static uint64_t listen_event_mask(void) {
    return CGEventMaskBit(kCGEventMouseMoved) |
           CGEventMaskBit(kCGEventLeftMouseDown) |
           CGEventMaskBit(kCGEventLeftMouseUp) |
           CGEventMaskBit(kCGEventRightMouseDown) |
           CGEventMaskBit(kCGEventRightMouseUp) |
           CGEventMaskBit(kCGEventOtherMouseDown) |
           CGEventMaskBit(kCGEventOtherMouseUp) |
           CGEventMaskBit(kCGEventLeftMouseDragged) |
           CGEventMaskBit(kCGEventRightMouseDragged) |
           CGEventMaskBit(kCGEventOtherMouseDragged) |
           CGEventMaskBit(kCGEventScrollWheel) |
           CGEventMaskBit(kCGEventKeyDown) |
           CGEventMaskBit(kCGEventKeyUp) |
           CGEventMaskBit(kCGEventFlagsChanged) |
           CGEventMaskBit(kCGEventSystemDefined);
}

static int is_keyboard_type(CGEventType type) {
    return type == kCGEventKeyDown || type == kCGEventKeyUp ||
           type == kCGEventFlagsChanged;
}

static int is_pointer_type(CGEventType type) {
    switch (type) {
        case kCGEventMouseMoved:
        case kCGEventLeftMouseDown:
        case kCGEventLeftMouseUp:
        case kCGEventRightMouseDown:
        case kCGEventRightMouseUp:
        case kCGEventOtherMouseDown:
        case kCGEventOtherMouseUp:
        case kCGEventLeftMouseDragged:
        case kCGEventRightMouseDragged:
        case kCGEventOtherMouseDragged:
        case kCGEventScrollWheel:
            return 1;
        default:
            return 0;
    }
}

static void record_event(gd_listen_taps *taps, int32_t tap_id,
                         CGEventType type, CGEventRef ev) {
    gd_listen_event rec;
    memset(&rec, 0, sizeof(rec));
    rec.seq = ++taps->seq;
    rec.timestamp_usec = now_usec();
    rec.type = (int32_t)type;
    rec.tap_id = tap_id;

    // Integer fields only; never read Unicode/string payloads (privacy red line).
    rec.f7 = CGEventGetIntegerValueField(ev, 7);
    rec.f40 = CGEventGetIntegerValueField(ev, kCGEventTargetUnixProcessID);
    rec.f41 = CGEventGetIntegerValueField(ev, kCGEventSourceUnixProcessID);
    rec.f42 = CGEventGetIntegerValueField(ev, kCGEventSourceUserData);
    rec.f45 = CGEventGetIntegerValueField(ev, kCGEventSourceStateID);
    rec.f51 = CGEventGetIntegerValueField(ev, 51);
    rec.f87 = CGEventGetIntegerValueField(ev, 87);
    rec.f91 = CGEventGetIntegerValueField(ev, kCGMouseEventWindowUnderMousePointer);
    rec.f92 = CGEventGetIntegerValueField(ev, kCGMouseEventWindowUnderMousePointerThatCanHandleThisEvent);
    rec.f101 = CGEventGetIntegerValueField(ev, 101);
    rec.source_state = (int32_t)rec.f45;

    if (is_keyboard_type(type)) {
        rec.keycode = (uint16_t)CGEventGetIntegerValueField(ev, kCGKeyboardEventKeycode);
        rec.hid_usage = gd_keycode_to_hid_usage(rec.keycode);
    }
    if (is_pointer_type(type)) {
        CGPoint pt = CGEventGetLocation(ev);
        rec.x = pt.x;
        rec.y = pt.y;
    }
    if (type == kCGEventScrollWheel) {
        rec.scroll_dy = CGEventGetIntegerValueField(ev, kCGScrollWheelEventDeltaAxis1);
        rec.scroll_dx = CGEventGetIntegerValueField(ev, kCGScrollWheelEventDeltaAxis2);
    }
    if (taps->cb) taps->cb(&rec, taps->user);
}

static CGEventRef tap_callback(CGEventTapProxy proxy, CGEventType type,
                               CGEventRef event, void *refcon) {
    (void)proxy;
    gd_tap_slot *slot = (gd_tap_slot *)refcon;
    if (!slot || !slot->owner || !event) return event;
    gd_listen_taps *taps = slot->owner;
    if (type == kCGEventTapDisabledByTimeout ||
        type == kCGEventTapDisabledByUserInput) {
        taps->disabled_count++;
        if (slot->port) CGEventTapEnable(slot->port, true);
        return event;
    }
    record_event(taps, slot->tap_id, type, event);
    return event;
}

static int create_one(gd_listen_taps *taps, int idx, int32_t tap_id,
                      CGEventTapLocation loc) {
    gd_tap_slot *slot = &taps->slots[idx];
    slot->owner = taps;
    slot->tap_id = tap_id;
    slot->port = CGEventTapCreate(loc, kCGHeadInsertEventTap,
                                  kCGEventTapOptionListenOnly,
                                  listen_event_mask(), tap_callback, slot);
    if (!slot->port) return -1;
    CFRunLoopSourceRef src = CFMachPortCreateRunLoopSource(kCFAllocatorDefault,
                                                            slot->port, 0);
    if (!src) {
        CFMachPortInvalidate(slot->port);
        CFRelease(slot->port);
        slot->port = NULL;
        return -1;
    }
    taps->sources[idx] = src;
    return 0;
}

int gd_listen_taps_create(unsigned points_mask, gd_listen_event_cb cb,
                          void *user, gd_listen_taps **out_taps,
                          unsigned *out_created_mask,
                          char *errbuf, size_t errcap) {
    if (!out_taps) return -1;
    *out_taps = NULL;
    if (errbuf && errcap > 0) errbuf[0] = '\0';
    if (!gd_listen_access_preflight()) {
        if (errbuf && errcap > 0) {
            snprintf(errbuf, errcap,
                     "{\"error\":\"listen_access_missing\",\"hint\":\"grant Input Monitoring / run from permitted app\"}");
        }
        return -1;
    }
    gd_listen_taps *taps = (gd_listen_taps *)calloc(1, sizeof(*taps));
    if (!taps) return -1;
    taps->cb = cb;
    taps->user = user;
    gd_own_tap_registry_init(&taps->own_registry);

    int ok = 0;
    if (points_mask & GD_LISTEN_HID) {
        if (create_one(taps, 0, GD_TAP_HID, kCGHIDEventTap) == 0) {
            taps->created_mask |= GD_LISTEN_HID;
            ok++;
        }
    }
    if (points_mask & GD_LISTEN_SESSION) {
        if (create_one(taps, 1, GD_TAP_SESSION, kCGSessionEventTap) == 0) {
            taps->created_mask |= GD_LISTEN_SESSION;
            ok++;
        }
    }
    if (points_mask & GD_LISTEN_ANNOTATED) {
        if (create_one(taps, 2, GD_TAP_ANNOTATED, kCGAnnotatedSessionEventTap) == 0) {
            taps->created_mask |= GD_LISTEN_ANNOTATED;
            ok++;
        }
    }
    if (ok == 0) {
        if (errbuf && errcap > 0) {
            snprintf(errbuf, errcap,
                     "{\"error\":\"tap_create_failed\",\"requested\":%u,\"listen_preflight\":%d}",
                     points_mask, gd_listen_access_preflight());
        }
        gd_listen_taps_destroy(taps);
        return -1;
    }
    if (errbuf && errcap > 0 && taps->created_mask != points_mask) {
        snprintf(errbuf, errcap,
                 "{\"warning\":\"tap_create_partial\",\"requested\":%u,\"created\":%u}",
                 points_mask, taps->created_mask);
    }
    *out_taps = taps;
    if (out_created_mask) *out_created_mask = taps->created_mask;
    return 0;
}

void gd_listen_taps_run(gd_listen_taps *taps, int duration_ms) {
    if (!taps) return;
    CFRunLoopRef rl = CFRunLoopGetCurrent();
    taps->runloop = rl;
    for (int i = 0; i < 3; i++) {
        if (taps->slots[i].port && taps->sources[i]) {
            CFRunLoopAddSource(rl, taps->sources[i], kCFRunLoopCommonModes);
            CGEventTapEnable(taps->slots[i].port, true);
        }
    }
    if (taps->own_registry.count == 0)
        gd_own_tap_register_current_process(&taps->own_registry);
    uint64_t start = now_usec();
    uint64_t deadline = duration_ms > 0 ? start + (uint64_t)duration_ms * 1000ULL : 0;
    while (!taps->stop) {
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.05, false);
        if (deadline != 0 && now_usec() >= deadline) break;
    }
    taps->runloop = NULL;
}

void gd_listen_taps_stop(gd_listen_taps *taps) {
    if (!taps) return;
    taps->stop = 1;
    if (taps->runloop) CFRunLoopStop(taps->runloop);
}

unsigned gd_listen_taps_created_mask(const gd_listen_taps *taps) {
    return taps ? taps->created_mask : 0;
}

uint64_t gd_listen_taps_disabled_count(const gd_listen_taps *taps) {
    return taps ? taps->disabled_count : 0;
}

void gd_listen_taps_destroy(gd_listen_taps *taps) {
    if (!taps) return;
    for (int i = 0; i < 3; i++) {
        if (taps->slots[i].port) CGEventTapEnable(taps->slots[i].port, false);
        if (taps->runloop && taps->sources[i]) {
            CFRunLoopRemoveSource(taps->runloop, taps->sources[i],
                                  kCFRunLoopCommonModes);
        }
        if (taps->sources[i]) {
            CFRunLoopSourceInvalidate(taps->sources[i]);
            CFRelease(taps->sources[i]);
            taps->sources[i] = NULL;
        }
        if (taps->slots[i].port) {
            CFMachPortInvalidate(taps->slots[i].port);
            CFRelease(taps->slots[i].port);
            taps->slots[i].port = NULL;
        }
    }
    free(taps);
}

int gd_listen_access_preflight(void) {
    return CGPreflightListenEventAccess() ? 1 : 0;
}

int gd_post_access_preflight(void) {
    return CGPreflightPostEventAccess() ? 1 : 0;
}

const char *gd_source_state_name(int64_t source_state) {
    switch (source_state) {
        case -1: return "private";
        case 0: return "combined";
        case 1: return "hid";
        default: return "other";
    }
}
