// SPDX-License-Identifier: MIT
// gd_active_taps.c — Five-tap creation, callbacks and own-tap registration.

#include "gd_active_taps_internal.h"
#include "gd_compat.h"
#include "gd_event_tap.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#ifndef kCGEventSystemDefined
#define kCGEventSystemDefined ((CGEventType)14)
#endif

static uint64_t now_usec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000ULL + (uint64_t)(ts.tv_nsec / 1000);
}

static uint64_t active_event_mask(void) {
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

typedef struct {
    int32_t tap_id;
    int bit;
    CGEventTapLocation location;
    CGEventTapPlacement placement;
    int annotated;
} gd_tap_def;

static const gd_tap_def kTapDefs[GD_ACTIVE_TAP_SLOTS] = {
    {GD_TAP_HID, GD_TAP_BIT_HID, kCGHIDEventTap, kCGHeadInsertEventTap, 0},
    {GD_TAP_SESSION, GD_TAP_BIT_SESSION, kCGSessionEventTap,
     kCGHeadInsertEventTap, 0},
    {GD_TAP_SESSION_TAIL, GD_TAP_BIT_SESSION_TAIL, kCGSessionEventTap,
     kCGTailAppendEventTap, 0},
    {GD_TAP_ANNOTATED_HEAD, GD_TAP_BIT_ANNOTATED_HEAD,
     kCGAnnotatedSessionEventTap, kCGHeadInsertEventTap, 1},
    {GD_TAP_ANNOTATED, GD_TAP_BIT_ANNOTATED, kCGAnnotatedSessionEventTap,
     kCGTailAppendEventTap, 1},
};

static CGEventRef tap_cb(CGEventTapProxy proxy, CGEventType type,
                         CGEventRef event, void *refcon) {
    (void)proxy;
    gd_active_tap_slot *slot = (gd_active_tap_slot *)refcon;
    if (!slot || !slot->owner || !event) return event;
    gd_active_taps *taps = slot->owner;
    if (type == kCGEventTapDisabledByTimeout ||
        type == kCGEventTapDisabledByUserInput) {
        taps->disabled_count++;
        if (slot->port) {
            CGEventTapEnable(slot->port, true);
            if (!CGEventTapIsEnabled(slot->port)) taps->disabled_rebuild = 1;
        }
        return event;
    }
    // Retired generation events pass straight through untouched.
    if (!slot->active || slot->generation != taps->generation) return event;
    gd_active_engine *e = taps->engine;
    gd_active_runtime *rt = taps->rt;
    if (!e || !rt) return event;
    uint64_t now = now_usec();
    gd_active_event aev;
    gd_event_from_cg(slot->tap_id, slot->generation, type, event, now, &aev);
    gd_active_result res;
    gd_active_runtime_process(rt, &aev, taps->sink, &res, now);
    if (res.normalized) gd_event_apply_to_cg(&res, event);
    if (res.consumed) return NULL;
    return event;
}

static void slot_release(gd_active_taps *taps, gd_active_tap_slot *s) {
    if (s->port) CGEventTapEnable(s->port, false);
    if (taps->runloop && s->source) {
        CFRunLoopRemoveSource(taps->runloop, s->source,
                              kCFRunLoopCommonModes);
    }
    if (s->source) {
        CFRunLoopSourceInvalidate(s->source);
        CFRelease(s->source);
        s->source = NULL;
    }
    if (s->port) {
        CFMachPortInvalidate(s->port);
        CFRelease(s->port);
        s->port = NULL;
    }
    s->active = 0;
}

void gd_active_taps_release_slots(gd_active_taps *taps) {
    for (int i = 0; i < GD_ACTIVE_TAP_SLOTS; i++) {
        slot_release(taps, &taps->slots[i]);
    }
    taps->created_mask = 0;
}

static int create_slot(gd_active_taps *taps, int idx, uint64_t mask) {
    const gd_tap_def *def = &kTapDefs[idx];
    gd_active_tap_slot *s = &taps->slots[idx];
    memset(s, 0, sizeof(*s));
    s->owner = taps;
    s->tap_id = def->tap_id;
    s->bit = def->bit;
    s->location = def->location;
    s->placement = def->placement;
    s->mask = mask;
    s->generation = taps->generation;
    s->port = CGEventTapCreate(def->location, def->placement,
                               kCGEventTapOptionDefault, mask, tap_cb, s);
    if (!s->port) return -1;
    s->source = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, s->port, 0);
    if (!s->source) {
        CFMachPortInvalidate(s->port);
        CFRelease(s->port);
        s->port = NULL;
        return -1;
    }
    s->active = 1;
    taps->created_mask |= (unsigned)def->bit;
    return 0;
}

int gd_active_taps_create_slots(gd_active_taps *taps) {
    gd_active_engine *e = taps->engine;
    int exclude = e ? gd_sysdef_excluded_from_annotated(e->cfg.macos_major)
                    : 1;
    uint64_t base = active_event_mask();
    uint64_t amask = gd_annotated_tap_mask(base, exclude);
    for (int i = 0; i < GD_ACTIVE_TAP_SLOTS; i++) {
        uint64_t mask = kTapDefs[i].annotated ? amask : base;
        if (create_slot(taps, i, mask) != 0) {
            gd_active_taps_release_slots(taps);
            return -1;
        }
    }
    if (!gd_tap_five_set_complete(taps->created_mask)) {
        gd_active_taps_release_slots(taps);
        return -1;
    }
    return 0;
}

int gd_active_taps_create(gd_active_engine *engine, gd_active_runtime *rt,
                          const gd_bridge_sink *sink, gd_active_taps **out,
                          unsigned *created_mask, char *err, size_t errcap) {
    if (err && errcap) err[0] = '\0';
    if (!engine || !rt || !out) {
        if (err && errcap) snprintf(err, errcap, "invalid_args");
        return -1;
    }
    *out = NULL;
    if (!gd_listen_access_preflight() || !gd_post_access_preflight()) {
        if (err && errcap) {
            snprintf(err, errcap,
                     "access_missing(listen=%d,post=%d,note=\"Input Monitoring + Accessibility required\")",
                     gd_listen_access_preflight(),
                     gd_post_access_preflight());
        }
        return -1;
    }
    gd_active_taps *taps = (gd_active_taps *)calloc(1, sizeof(*taps));
    if (!taps) {
        if (err && errcap) snprintf(err, errcap, "alloc_failed");
        return -1;
    }
    taps->engine = engine;
    taps->rt = rt;
    taps->sink = sink;
    taps->generation = 1;
    gd_active_set_generation(engine, taps->generation);
    gd_tap_generations_init(&taps->gens);
    gd_tap_retry_init(&taps->retry);
    gd_tap_reseat_limiter_init(&taps->limiter);
    gd_own_tap_registry_init(&taps->own_taps);
    taps->own_taps.ignore_any_same_pid_listen_only = 1;
    gd_own_tap_register_current_process(&taps->own_taps);
    if (gd_active_taps_create_slots(taps) != 0) {
        gd_tap_retry_failed(&taps->retry, now_usec());
        if (err && errcap) snprintf(err, errcap, "tap_create_failed");
        free(taps);
        return -1;
    }
    gd_tap_retry_succeeded(&taps->retry);
    *out = taps;
    if (created_mask) *created_mask = taps->created_mask;
    return 0;
}
