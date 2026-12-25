// SPDX-License-Identifier: MIT
// gd_active_taps_order.c — Lifecycle, foreign-tap reseat and generation policy.

#include "gd_active_taps_internal.h"
#include "gd_event_tap.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static uint64_t now_usec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000ULL + (uint64_t)(ts.tv_nsec / 1000);
}

int gd_active_taps_attach(gd_active_taps *taps) {
    if (!taps) return -1;
    CFRunLoopRef rl = CFRunLoopGetCurrent();
    taps->runloop = rl;
    for (int i = 0; i < GD_ACTIVE_TAP_SLOTS; i++) {
        gd_active_tap_slot *s = &taps->slots[i];
        if (!s->port || !s->source) continue;
        CFRunLoopAddSource(rl, s->source, kCFRunLoopCommonModes);
        CGEventTapEnable(s->port, true);
    }
    return 0;
}

void gd_active_taps_detach(gd_active_taps *taps) {
    if (!taps) return;
    for (int i = 0; i < GD_ACTIVE_TAP_SLOTS; i++) {
        gd_active_tap_slot *s = &taps->slots[i];
        if (taps->runloop && s->source) {
            CFRunLoopRemoveSource(taps->runloop, s->source,
                                  kCFRunLoopCommonModes);
        }
        if (s->port) CGEventTapEnable(s->port, false);
    }
}

void gd_active_taps_destroy(gd_active_taps *taps) {
    if (!taps) return;
    gd_active_taps_detach(taps);
    gd_active_taps_release_slots(taps);
    free(taps);
}

void gd_active_taps_suspend(gd_active_taps *taps) {
    if (!taps) return;
    gd_active_taps_release_slots(taps);
    taps->generation++;
    if (taps->generation == 0) taps->generation = 1;
    gd_active_set_generation(taps->engine, taps->generation);
    taps->disabled_rebuild = 0;
}

int gd_active_taps_rebuild(gd_active_taps *taps) {
    if (!taps) return -1;
    gd_active_taps_release_slots(taps);
    taps->generation++;
    if (taps->generation == 0) taps->generation = 1;
    gd_active_set_generation(taps->engine, taps->generation);
    gd_tap_generation_bump(&taps->gens.hid_gen);
    gd_tap_generation_bump(&taps->gens.session_tail_gen);
    gd_tap_generation_bump(&taps->gens.annotated_head_gen);
    gd_tap_generation_bump(&taps->gens.annotated_gen);
    if (gd_active_taps_create_slots(taps) != 0) {
        gd_tap_retry_failed(&taps->retry, now_usec());
        taps->disabled_rebuild = 0;
        return -1;
    }
    if (taps->runloop) gd_active_taps_attach(taps);
    gd_tap_retry_succeeded(&taps->retry);
    taps->rebuilds++;
    taps->disabled_rebuild = 0;
    return 0;
}

static int rebuild_allowed(gd_active_taps *taps, uint64_t now_usec_val) {
    if (!gd_tap_reseat_limiter_allow(&taps->limiter, now_usec_val)) {
        taps->reseat_denied++;
        return 0;
    }
    return 1;
}

int gd_active_taps_check_order(gd_active_taps *taps, uint64_t now_usec_val) {
    if (!taps) return -1;
    gd_own_tap_register_current_process(&taps->own_taps);
    if (taps->disabled_rebuild && gd_tap_disabled_requires_rebuild(0)) {
        if (rebuild_allowed(taps, now_usec_val)) {
            return gd_active_taps_rebuild(taps);
        }
        return 0;
    }
    uint32_t count = 0;
    if (CGGetEventTapList(0, NULL, &count) != kCGErrorSuccess || count == 0 ||
        count > 256) {
        return 0;
    }
    CGEventTapInformation *raw = (CGEventTapInformation *)calloc(
        count, sizeof(CGEventTapInformation));
    gd_tap_info *infos = (gd_tap_info *)calloc(count, sizeof(gd_tap_info));
    if (!raw || !infos) {
        free(raw);
        free(infos);
        return -1;
    }
    uint32_t actual = 0;
    if (CGGetEventTapList(count, raw, &actual) != kCGErrorSuccess) actual = 0;
    for (uint32_t i = 0; i < actual; i++) {
        infos[i].event_tap_id = raw[i].eventTapID;
        infos[i].tap_point = (int32_t)raw[i].tapPoint;
        infos[i].options = (uint32_t)raw[i].options;
        infos[i].events_of_interest = (uint64_t)raw[i].eventsOfInterest;
        infos[i].tapping_pid = raw[i].tappingProcess;
        infos[i].process_being_tapped = raw[i].processBeingTapped;
        infos[i].enabled = raw[i].enabled ? 1 : 0;
    }
    int foreign = 0;
    pid_t me = getpid();
    for (int i = 0; i < GD_ACTIVE_TAP_SLOTS; i++) {
        const gd_active_tap_slot *s = &taps->slots[i];
        if (!s->active || !s->port) continue;
        if (gd_tap_list_has_newer_foreign(infos, actual, me, s->location,
                                          s->mask, &taps->own_taps)) {
            foreign = 1;
            break;
        }
    }
    free(raw);
    free(infos);
    if (!foreign) return 0;
    if (rebuild_allowed(taps, now_usec_val)) {
        return gd_active_taps_rebuild(taps);
    }
    return 0;
}

void gd_active_taps_stop(gd_active_taps *taps) {
    if (!taps) return;
    taps->stop = 1;
    if (taps->runloop) CFRunLoopStop(taps->runloop);
}

unsigned gd_active_taps_created_mask(const gd_active_taps *taps) {
    return taps ? taps->created_mask : 0;
}

uint64_t gd_active_taps_disabled_count(const gd_active_taps *taps) {
    return taps ? taps->disabled_count : 0;
}

int gd_active_taps_rebuilds(const gd_active_taps *taps) {
    return taps ? (int)taps->rebuilds : 0;
}

uint64_t gd_active_taps_generation(const gd_active_taps *taps) {
    return taps ? taps->generation : 0;
}

int gd_active_taps_complete(const gd_active_taps *taps) {
    return taps ? gd_tap_five_set_complete(taps->created_mask) : 0;
}

uint64_t gd_active_taps_reseat_denied(const gd_active_taps *taps) {
    return taps ? taps->reseat_denied : 0;
}
