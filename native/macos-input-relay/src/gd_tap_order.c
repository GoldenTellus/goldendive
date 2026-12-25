// SPDX-License-Identifier: MIT
// gd_tap_order.c — Tap ordering/reseat/fallback pure logic.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/common/sd_tap_order.h and
// src/app/sd_event_tap.m. Modifications Copyright (c) 2026 goldendive contributors.

#include "gd_tap_order.h"

#include <string.h>
#include <unistd.h>

void gd_own_tap_registry_init(gd_own_tap_registry *reg) {
    if (!reg) return;
    memset(reg, 0, sizeof(*reg));
}

int gd_own_tap_registry_add(gd_own_tap_registry *reg, const gd_own_tap *tap) {
    if (!reg || !tap) return -1;
    if (reg->count >= GD_OWN_TAP_CAP) return -1;
    reg->items[reg->count++] = *tap;
    return 0;
}

int gd_own_tap_registry_contains(const gd_own_tap_registry *reg,
                                 const gd_tap_info *info) {
    if (!reg || !info) return 0;
    if (reg->ignore_any_same_pid_listen_only &&
        info->tapping_pid == getpid() && info->options == 1) {
        return 1;
    }
    for (int i = 0; i < reg->count; i++) {
        const gd_own_tap *t = &reg->items[i];
        if (t->tap_point != info->tap_point) continue;
        if (t->pid != info->tapping_pid) continue;
        if (t->tap_id != 0 && t->tap_id != info->event_tap_id) continue;
        if (t->mask != 0 && t->mask != info->events_of_interest) continue;
        if (t->listen_only && info->options != 1) continue;
        return 1;
    }
    return 0;
}

int gd_tap_list_has_newer_foreign(const gd_tap_info *list, uint32_t count,
                                  pid_t my_pid, int32_t tap_point,
                                  uint64_t my_mask,
                                  const gd_own_tap_registry *own_taps) {
    if (!list || count == 0 || my_mask == 0) return 0;
    int saw_foreign_newer = 0;
    for (uint32_t i = 0; i < count; i++) {
        const gd_tap_info *t = &list[i];
        if (t->tap_point != tap_point) continue;
        if (t->tapping_pid == my_pid) {
            if (!t->enabled) continue;
            if (t->process_being_tapped != 0) continue;
            // Registered own listen-only taps never end the scan like an active
            // tap and never trigger a foreign-tap reseat.
            if (gd_own_tap_registry_contains(own_taps, t)) continue;
            if (t->events_of_interest != my_mask) continue;
            return saw_foreign_newer;
        }
        if (!t->enabled || t->process_being_tapped != 0) continue;
        if ((t->events_of_interest & my_mask) == 0) continue;
        if (gd_own_tap_registry_contains(own_taps, t)) continue;
        saw_foreign_newer = 1;
    }
    return 0;
}

void gd_tap_reseat_limiter_init(gd_tap_reseat_limiter *lim) {
    if (lim) memset(lim, 0, sizeof(*lim));
}

int gd_tap_reseat_limiter_allow(gd_tap_reseat_limiter *lim, uint64_t now_usec) {
    if (!lim) return 0;
    if (lim->backoff_until_usec != 0 && now_usec < lim->backoff_until_usec) {
        return 0;
    }
    if (lim->last_allowed_usec != 0 && now_usec >= lim->last_allowed_usec &&
        (now_usec - lim->last_allowed_usec) < GD_TAP_RESEAT_MIN_GAP_USEC) {
        return 0;
    }
    int kept = 0;
    for (int i = 0; i < lim->count && i < GD_TAP_RESEAT_BURST_MAX; i++) {
        uint64_t t = lim->recent_usec[i];
        if (now_usec >= t && (now_usec - t) < GD_TAP_RESEAT_WINDOW_USEC) {
            lim->recent_usec[kept++] = t;
        }
    }
    lim->count = kept;
    if (lim->count >= GD_TAP_RESEAT_BURST_MAX) {
        lim->backoff_until_usec = now_usec + GD_TAP_RESEAT_BACKOFF_USEC;
        return 0;
    }
    lim->recent_usec[lim->count++] = now_usec;
    lim->last_allowed_usec = now_usec;
    lim->backoff_until_usec = 0;
    return 1;
}

int gd_tap_five_set_complete(unsigned created_mask) {
    return (created_mask & GD_TAP_BIT_ALL) == GD_TAP_BIT_ALL;
}

uint32_t gd_tap_health_interval_ms(int taps_ready, int prereqs_ready) {
    return (taps_ready && prereqs_ready) ? 5000u : 1000u;
}

int gd_tap_disabled_requires_rebuild(int reenable_all_ok) {
    return reenable_all_ok ? 0 : 1;
}

void gd_tap_generations_init(gd_tap_generations *g) {
    if (!g) return;
    g->hid_gen = 1;
    g->session_tail_gen = 1;
    g->annotated_head_gen = 1;
    g->annotated_gen = 1;
}

uint64_t gd_tap_generation_bump(uint64_t *slot) {
    if (!slot) return 0;
    (*slot)++;
    if (*slot == 0) *slot = 1;
    return *slot;
}

int gd_tap_generation_is_current(const gd_tap_generations *g, int32_t tap_id,
                                 uint64_t tap_gen) {
    if (!g) return 0;
    switch (tap_id) {
        case 1: return tap_gen == g->hid_gen;
        case 3: return tap_gen == g->annotated_gen;
        case 4: return tap_gen == g->session_tail_gen;
        case 5: return tap_gen == g->annotated_head_gen;
        default: return 1; // session (2) is not hot-swapped by generation
    }
}

void gd_tap_retry_init(gd_tap_retry_state *r) {
    if (!r) return;
    r->consecutive_failures = 0;
    r->next_attempt_usec = 0;
}

void gd_tap_retry_failed(gd_tap_retry_state *r, uint64_t now_usec) {
    if (!r) return;
    r->consecutive_failures++;
    // Incomplete set always retries after 1s (upstream failure path).
    r->next_attempt_usec = now_usec + 1000000ULL;
}

int gd_tap_retry_due(const gd_tap_retry_state *r, uint64_t now_usec) {
    if (!r) return 1;
    if (r->next_attempt_usec == 0) return 1;
    return now_usec >= r->next_attempt_usec;
}

void gd_tap_retry_succeeded(gd_tap_retry_state *r) {
    if (!r) return;
    r->consecutive_failures = 0;
    r->next_attempt_usec = 0;
}
