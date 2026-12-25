// SPDX-License-Identifier: MIT
// gd_relay_queue.c — 256-slot relay queue and keyboard state prediction.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/app/sd_hid_relay.m.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "gd_relay_queue.h"
#include "gd_hid_keymap.h"

#include <math.h>
#include <string.h>

void gd_relay_queue_init(gd_relay_queue *q) {
    if (!q) return;
    memset(q, 0, sizeof(*q));
    q->epoch = 1;
}

int8_t gd_clamp_int8(double v, int max_abs) {
    if (max_abs < 1) max_abs = 1;
    if (max_abs > 127) max_abs = 127;
    if (v > (double)max_abs) return (int8_t)max_abs;
    if (v < -(double)max_abs) return (int8_t)(-max_abs);
    return (int8_t)lround(v);
}

int gd_keys6_has_any(const uint8_t keys6[GD_RELAY_KEYS6]) {
    for (int i = 0; i < GD_RELAY_KEYS6; i++) {
        if (keys6[i] != 0) return 1;
    }
    return 0;
}

void gd_keys6_insert(uint8_t keys6[GD_RELAY_KEYS6], uint8_t usage) {
    if (usage == 0) return;
    for (int i = 0; i < GD_RELAY_KEYS6; i++) {
        if (keys6[i] == usage) return;
    }
    for (int i = 0; i < GD_RELAY_KEYS6; i++) {
        if (keys6[i] == 0) { keys6[i] = usage; return; }
    }
    // 6KRO overflow: drop oldest key (upstream behavior).
    memmove(&keys6[0], &keys6[1], GD_RELAY_KEYS6 - 1);
    keys6[GD_RELAY_KEYS6 - 1] = usage;
}

void gd_keys6_erase(uint8_t keys6[GD_RELAY_KEYS6], uint8_t usage) {
    if (usage == 0) return;
    for (int i = 0; i < GD_RELAY_KEYS6; i++) {
        if (keys6[i] == usage) keys6[i] = 0;
    }
}

void gd_relay_apply_kbd_state(const gd_relay_item *it,
                              uint8_t *explicit_mods,
                              uint8_t *effective_mods,
                              uint8_t keys6[GD_RELAY_KEYS6]) {
    uint8_t mod_bit = gd_keycode_to_modifier_bit(it->keycode);
    uint8_t usage = gd_keycode_to_hid_usage(it->keycode);
    if (it->kind == GD_RELAY_FLAGS) {
        *explicit_mods = gd_modifier_mask_from_flags((CGEventFlags)it->cg_flags);
        *effective_mods = *explicit_mods;
    } else if (it->kind == GD_RELAY_KEY_DOWN) {
        uint8_t ev_mods = gd_modifier_mask_from_flags((CGEventFlags)it->cg_flags);
        if (mod_bit) {
            *explicit_mods |= mod_bit;
            *effective_mods = (uint8_t)(*explicit_mods | ev_mods);
        } else {
            *effective_mods = (uint8_t)(*explicit_mods | ev_mods);
            if (usage) gd_keys6_insert(keys6, usage);
        }
    } else if (it->kind == GD_RELAY_KEY_UP) {
        if (mod_bit) {
            *explicit_mods &= (uint8_t)(~mod_bit);
            *effective_mods = *explicit_mods;
        } else {
            if (usage) gd_keys6_erase(keys6, usage);
            if (!gd_keys6_has_any(keys6)) {
                *effective_mods = *explicit_mods;
            } else {
                *effective_mods = (uint8_t)(*explicit_mods |
                    gd_modifier_mask_from_flags((CGEventFlags)it->cg_flags));
            }
        }
    }
}

static void queue_remove_at(gd_relay_queue *q, int logical_idx) {
    if (logical_idx <= 0) {
        q->head = (q->head + 1) % GD_RELAY_QUEUE_CAP;
        q->count--;
        return;
    }
    for (int i = logical_idx; i < q->count - 1; i++) {
        int dst = (q->head + i) % GD_RELAY_QUEUE_CAP;
        int src = (q->head + i + 1) % GD_RELAY_QUEUE_CAP;
        q->items[dst] = q->items[src];
    }
    q->tail = (q->tail + GD_RELAY_QUEUE_CAP - 1) % GD_RELAY_QUEUE_CAP;
    q->count--;
}

static int queue_evict_oldest_move(gd_relay_queue *q) {
    for (int i = 0; i < q->count; i++) {
        int idx = (q->head + i) % GD_RELAY_QUEUE_CAP;
        if (q->items[idx].kind == GD_RELAY_MOUSE_MOVE) {
            queue_remove_at(q, i);
            q->evicted_moves++;
            return 1;
        }
    }
    return 0;
}

static uint64_t queue_enqueue_reset_locked(gd_relay_queue *q) {
    q->epoch++;
    if (q->epoch == 0) q->epoch = 1;
    q->queued_explicit_mod_mask = 0;
    q->queued_mod_mask = 0;
    memset(q->queued_keys6, 0, sizeof(q->queued_keys6));
    gd_relay_item it;
    memset(&it, 0, sizeof(it));
    it.kind = GD_RELAY_RESET_ALL;
    it.generation = q->epoch;
    q->head = 0;
    q->tail = 1;
    q->count = 1;
    q->items[0] = it;
    return q->epoch;
}

int gd_relay_enqueue(gd_relay_queue *q, const gd_relay_item *it) {
    if (!q || !it) return 1;
    if (it->kind == GD_RELAY_RESET_ALL) {
        queue_enqueue_reset_locked(q);
        q->enqueued++;
        return 0;
    }
    // Coalesce consecutive MouseMove items.
    if (it->kind == GD_RELAY_MOUSE_MOVE && q->count > 0) {
        int last = (q->tail + GD_RELAY_QUEUE_CAP - 1) % GD_RELAY_QUEUE_CAP;
        if (q->items[last].kind == GD_RELAY_MOUSE_MOVE) {
            gd_relay_item queued = *it;
            queued.generation = q->epoch;
            q->items[last] = queued;
            q->coalesced++;
            q->enqueued++;
            return 0;
        }
    }
    if (q->count >= GD_RELAY_QUEUE_CAP) {
        if (!queue_evict_oldest_move(q)) {
            if (it->kind == GD_RELAY_MOUSE_MOVE) {
                q->dropped_moves++;
                return 1;
            }
            // Non-move backlog full: reset barrier first, then keep this item.
            queue_enqueue_reset_locked(q);
            q->overflow_resets++;
        }
    }
    if (it->kind == GD_RELAY_KEY_DOWN || it->kind == GD_RELAY_KEY_UP ||
        it->kind == GD_RELAY_FLAGS) {
        gd_relay_apply_kbd_state(it, &q->queued_explicit_mod_mask,
                                 &q->queued_mod_mask, q->queued_keys6);
    }
    gd_relay_item queued = *it;
    queued.generation = q->epoch;
    q->items[q->tail] = queued;
    q->tail = (q->tail + 1) % GD_RELAY_QUEUE_CAP;
    q->count++;
    q->enqueued++;
    return 0;
}

void gd_relay_enqueue_reset_all(gd_relay_queue *q) {
    if (!q) return;
    queue_enqueue_reset_locked(q);
    q->enqueued++;
}

int gd_relay_dequeue(gd_relay_queue *q, gd_relay_item *out) {
    if (!q || !out) return 0;
    while (q->count > 0) {
        gd_relay_item it = q->items[q->head];
        q->head = (q->head + 1) % GD_RELAY_QUEUE_CAP;
        q->count--;
        if (it.generation != q->epoch) continue; // stale pre-barrier item
        while (it.kind == GD_RELAY_MOUSE_MOVE && q->count > 0) {
            gd_relay_item nxt = q->items[q->head];
            if (nxt.kind != GD_RELAY_MOUSE_MOVE || nxt.generation != it.generation) break;
            it = nxt;
            q->head = (q->head + 1) % GD_RELAY_QUEUE_CAP;
            q->count--;
        }
        *out = it;
        return 1;
    }
    return 0;
}

int gd_relay_is_noop_flags_changed(const gd_relay_queue *q, uint8_t new_mod) {
    if (!q) return 0;
    return new_mod == q->queued_mod_mask &&
           q->queued_explicit_mod_mask == new_mod;
}

uint64_t gd_relay_epoch(const gd_relay_queue *q) {
    return q ? q->epoch : 0;
}

int gd_relay_epoch_current(const gd_relay_queue *q, uint64_t generation) {
    return q && q->epoch == generation;
}

int gd_relay_count(const gd_relay_queue *q) {
    return q ? q->count : 0;
}
