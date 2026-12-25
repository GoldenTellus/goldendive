// SPDX-License-Identifier: MIT
// gd_relay_queue.h — 256-slot HID relay queue, coalescing/eviction/epoch barrier
// and queued keyboard-state prediction.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/app/sd_hid_relay.m.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#ifndef GD_RELAY_QUEUE_H
#define GD_RELAY_QUEUE_H

#include <stdint.h>

#define GD_RELAY_QUEUE_CAP 256
#define GD_RELAY_KEYS6 6
#define GD_HID_BTN_LEFT   (1u << 0)
#define GD_HID_BTN_RIGHT  (1u << 1)
#define GD_HID_BTN_MIDDLE (1u << 2)

typedef enum {
    GD_RELAY_MOUSE_MOVE = 1,
    GD_RELAY_MOUSE_DOWN = 2,
    GD_RELAY_MOUSE_UP = 3,
    GD_RELAY_SCROLL = 4,
    GD_RELAY_KEY_DOWN = 5,
    GD_RELAY_KEY_UP = 6,
    GD_RELAY_FLAGS = 7,
    GD_RELAY_RESET_ALL = 8,
} gd_relay_kind;

typedef struct {
    int kind;
    double x;
    double y;
    uint8_t button_bit;
    int8_t wheel_y;
    int8_t wheel_x;
    uint16_t keycode;
    uint64_t cg_flags;
    uint64_t generation; // epoch captured at enqueue; stale items are discarded
} gd_relay_item;

typedef struct {
    gd_relay_item items[GD_RELAY_QUEUE_CAP];
    int head;
    int tail;
    int count;
    uint64_t epoch;

    // Synchronous queued keyboard prediction (protected by queue owner's lock).
    uint8_t queued_explicit_mod_mask;
    uint8_t queued_mod_mask;
    uint8_t queued_keys6[GD_RELAY_KEYS6];

    // Diagnostics.
    uint64_t enqueued;
    uint64_t coalesced;
    uint64_t evicted_moves;
    uint64_t overflow_resets;
    uint64_t dropped_moves;
} gd_relay_queue;

void gd_relay_queue_init(gd_relay_queue *q);
int8_t gd_clamp_int8(double v, int max_abs);
int gd_keys6_has_any(const uint8_t keys6[GD_RELAY_KEYS6]);
void gd_keys6_insert(uint8_t keys6[GD_RELAY_KEYS6], uint8_t usage);
void gd_keys6_erase(uint8_t keys6[GD_RELAY_KEYS6], uint8_t usage);

// Apply KEY_DOWN/KEY_UP/FLAGS to a keyboard state triplet (6KRO + modifiers).
void gd_relay_apply_kbd_state(const gd_relay_item *it,
                              uint8_t *explicit_mods,
                              uint8_t *effective_mods,
                              uint8_t keys6[GD_RELAY_KEYS6]);

// Enqueue. Returns 0 on success, 1 if a move was dropped due to a full queue.
// RESET_ALL replaces the backlog with a barrier and increments the epoch.
int gd_relay_enqueue(gd_relay_queue *q, const gd_relay_item *it);
void gd_relay_enqueue_reset_all(gd_relay_queue *q);

// Pop the next live item, coalescing consecutive MOUSE_MOVE items of the same
// generation. Returns 1 if an item was written, 0 if empty. Stale-generation
// items (generation != q->epoch) are skipped.
int gd_relay_dequeue(gd_relay_queue *q, gd_relay_item *out);

// Synchronous no-op FlagsChanged prediction (matches upstream race fix).
int gd_relay_is_noop_flags_changed(const gd_relay_queue *q, uint8_t new_mod);

uint64_t gd_relay_epoch(const gd_relay_queue *q);
int gd_relay_epoch_current(const gd_relay_queue *q, uint64_t generation);
int gd_relay_count(const gd_relay_queue *q);

#endif // GD_RELAY_QUEUE_H
