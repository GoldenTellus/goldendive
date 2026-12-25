// SPDX-License-Identifier: MIT
// gd_active_taps_internal.h — shared shape between taps creation and run loop.

#ifndef GD_ACTIVE_TAPS_INTERNAL_H
#define GD_ACTIVE_TAPS_INTERNAL_H

#include "gd_active_taps.h"
#include "gd_tap_order.h"

#include <CoreFoundation/CoreFoundation.h>
#include <CoreGraphics/CoreGraphics.h>

#define GD_ACTIVE_TAP_SLOTS 5

typedef struct {
    gd_active_taps *owner;
    int32_t tap_id;
    int bit;
    CGEventTapLocation location;
    CGEventTapPlacement placement;
    uint64_t mask;
    CFMachPortRef port;
    CFRunLoopSourceRef source;
    uint64_t generation;
    int active;
} gd_active_tap_slot;

struct gd_active_taps {
    gd_active_tap_slot slots[GD_ACTIVE_TAP_SLOTS];
    gd_active_engine *engine;
    gd_active_runtime *rt;
    const gd_bridge_sink *sink;
    CFRunLoopRef runloop;
    unsigned created_mask;
    uint64_t generation;
    volatile int stop;
    uint64_t disabled_count;
    uint64_t rebuilds;
    uint64_t reseat_denied;
    int disabled_rebuild;
    int saw_incomplete;
    gd_tap_generations gens;
    gd_tap_retry_state retry;
    gd_tap_reseat_limiter limiter;
    gd_own_tap_registry own_taps;
    char err[192];
};

int gd_active_taps_attach(gd_active_taps *taps);
void gd_active_taps_detach(gd_active_taps *taps);
void gd_active_taps_suspend(gd_active_taps *taps);
void gd_active_taps_release_slots(gd_active_taps *taps);
int gd_active_taps_create_slots(gd_active_taps *taps);

#endif // GD_ACTIVE_TAPS_INTERNAL_H
