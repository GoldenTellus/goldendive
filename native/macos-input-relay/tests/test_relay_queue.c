// SPDX-License-Identifier: MIT
// test_relay_queue.c — 256-slot queue, coalescing/eviction/epoch, 6KRO state.

#include "gd_relay_queue.h"
#include "gd_hid_keymap.h"

#include <assert.h>
#include <stdio.h>
#include <string.h>

static gd_relay_item move_item(double x, double y) {
    gd_relay_item it;
    memset(&it, 0, sizeof(it));
    it.kind = GD_RELAY_MOUSE_MOVE;
    it.x = x; it.y = y;
    return it;
}

static gd_relay_item key_item(int kind, uint16_t kc, uint64_t flags) {
    gd_relay_item it;
    memset(&it, 0, sizeof(it));
    it.kind = kind;
    it.keycode = kc;
    it.cg_flags = flags;
    return it;
}

static void test_move_coalesce(void) {
    gd_relay_queue q;
    gd_relay_queue_init(&q);
    assert(q.epoch == 1 && gd_relay_count(&q) == 0);
    gd_relay_item m1 = move_item(10, 20);
    gd_relay_item m2 = move_item(30, 40);
    gd_relay_item m3 = move_item(50, 60);
    assert(gd_relay_enqueue(&q, &m1) == 0);
    assert(gd_relay_enqueue(&q, &m2) == 0);
    assert(gd_relay_enqueue(&q, &m3) == 0);
    assert(gd_relay_count(&q) == 1);
    assert(q.coalesced == 2);
    gd_relay_item out;
    assert(gd_relay_dequeue(&q, &out) == 1);
    assert(out.kind == GD_RELAY_MOUSE_MOVE && out.x == 50 && out.y == 60);
    assert(gd_relay_dequeue(&q, &out) == 0);

    // Zero-delta helper items are not filtered here; classifier handles them.
    gd_relay_item d1 = move_item(1, 1);
    gd_relay_item d2 = move_item(2, 2);
    gd_relay_enqueue(&q, &d1);
    gd_relay_enqueue(&q, &d2);
    gd_relay_item k = key_item(GD_RELAY_KEY_DOWN, 0x00, 0);
    gd_relay_enqueue(&q, &k);
    gd_relay_enqueue(&q, &m1);
    assert(gd_relay_count(&q) == 3);
    gd_relay_dequeue(&q, &out);
    assert(out.x == 2 && out.y == 2); // coalesce only consecutive moves
    puts("[PASS] move coalescing");
}

static void test_kbd_state_prediction(void) {
    gd_relay_queue q;
    gd_relay_queue_init(&q);
    gd_relay_item shift_down = key_item(GD_RELAY_KEY_DOWN, 0x38, kCGEventFlagMaskShift);
    gd_relay_enqueue(&q, &shift_down);
    assert(q.queued_explicit_mod_mask == GD_HID_MOD_LSHIFT);
    assert(q.queued_mod_mask == GD_HID_MOD_LSHIFT);
    assert(gd_relay_is_noop_flags_changed(&q, GD_HID_MOD_LSHIFT) == 1);
    assert(gd_relay_is_noop_flags_changed(&q, 0) == 0);

    gd_relay_item flags = key_item(GD_RELAY_FLAGS, 0x38, 0);
    gd_relay_enqueue(&q, &flags);
    assert(q.queued_explicit_mod_mask == 0 && q.queued_mod_mask == 0);
    assert(gd_relay_is_noop_flags_changed(&q, 0) == 1);

    gd_relay_item a_down = key_item(GD_RELAY_KEY_DOWN, 0x00, kCGEventFlagMaskCommand);
    gd_relay_enqueue(&q, &a_down);
    assert(q.queued_keys6[0] == 0x04); // A usage
    assert(q.queued_mod_mask == GD_HID_MOD_LGUI);
    gd_relay_item a_up = key_item(GD_RELAY_KEY_UP, 0x00, 0);
    gd_relay_enqueue(&q, &a_up);
    assert(!gd_keys6_has_any(q.queued_keys6));
    assert(q.queued_mod_mask == 0); // explicit mods only after last key up
    puts("[PASS] queued keyboard state prediction");
}

static void test_keys6_overflow(void) {
    uint8_t keys6[6] = {0};
    for (int i = 0; i < 7; i++) gd_keys6_insert(keys6, (uint8_t)(0x04 + i));
    // Oldest usage 0x04 dropped, last 6 retained in order.
    assert(keys6[0] == 0x05 && keys6[5] == 0x0A);
    gd_keys6_erase(keys6, 0x07);
    assert(keys6[2] == 0);
    gd_keys6_insert(keys6, 0x07);
    assert(keys6[2] == 0x07);
    puts("[PASS] 6KRO overflow/erase");
}

static void test_overflow_and_eviction(void) {
    gd_relay_queue q;
    gd_relay_queue_init(&q);
    // Fill with key downs; then a move is dropped (no evictable move).
    for (int i = 0; i < GD_RELAY_QUEUE_CAP; i++) {
        gd_relay_item k = key_item(GD_RELAY_KEY_DOWN, (uint16_t)(0x04 + (i % 20)), 0);
        assert(gd_relay_enqueue(&q, &k) == 0);
    }
    assert(gd_relay_count(&q) == GD_RELAY_QUEUE_CAP);
    gd_relay_item m = move_item(1, 1);
    assert(gd_relay_enqueue(&q, &m) == 1);
    assert(q.dropped_moves == 1);

    // A non-move overflow inserts a ResetAll barrier (new epoch) before the item.
    uint64_t epoch_before = gd_relay_epoch(&q);
    gd_relay_item k = key_item(GD_RELAY_KEY_DOWN, 0x00, 0);
    assert(gd_relay_enqueue(&q, &k) == 0);
    assert(gd_relay_epoch(&q) == epoch_before + 1);
    assert(q.overflow_resets == 1);
    assert(gd_relay_count(&q) == 2);
    gd_relay_item out;
    assert(gd_relay_dequeue(&q, &out) == 1);
    assert(out.kind == GD_RELAY_RESET_ALL && out.generation == epoch_before + 1);
    assert(gd_relay_dequeue(&q, &out) == 1);
    assert(out.kind == GD_RELAY_KEY_DOWN && out.generation == epoch_before + 1);

    // When a move exists, overflow evicts the oldest move without epoch reset.
    gd_relay_queue_init(&q);
    gd_relay_enqueue(&q, &m);
    for (int i = 0; i < GD_RELAY_QUEUE_CAP - 1; i++) {
        gd_relay_item kk = key_item(GD_RELAY_KEY_UP, (uint16_t)(0x04 + (i % 20)), 0);
        assert(gd_relay_enqueue(&q, &kk) == 0);
    }
    assert(gd_relay_count(&q) == GD_RELAY_QUEUE_CAP);
    uint64_t ep = gd_relay_epoch(&q);
    gd_relay_item k2 = key_item(GD_RELAY_KEY_DOWN, 0x00, 0);
    assert(gd_relay_enqueue(&q, &k2) == 0);
    assert(gd_relay_epoch(&q) == ep);
    assert(q.evicted_moves == 1);
    assert(gd_relay_count(&q) == GD_RELAY_QUEUE_CAP);
    // Oldest move was removed so first item is a key event.
    assert(gd_relay_dequeue(&q, &out) == 1);
    assert(out.kind == GD_RELAY_KEY_UP);

    // ResetAll clears backlog and bumps epoch.
    gd_relay_enqueue_reset_all(&q);
    assert(gd_relay_count(&q) == 1);
    assert(gd_relay_epoch(&q) == ep + 1);
    assert(gd_relay_dequeue(&q, &out) == 1 && out.kind == GD_RELAY_RESET_ALL);
    assert(gd_relay_dequeue(&q, &out) == 0);
    puts("[PASS] 256-slot overflow, move eviction, reset barrier/epoch");
}

static void test_clamp(void) {
    assert(gd_clamp_int8(300, 20) == 20);
    assert(gd_clamp_int8(-300, 20) == -20);
    assert(gd_clamp_int8(3.6, 20) == 4);
    assert(gd_clamp_int8(-3.6, 20) == -4);
    assert(gd_clamp_int8(0, 0) == 0);
    puts("[PASS] int8 clamp");
}

int main(void) {
    test_move_coalesce();
    test_kbd_state_prediction();
    test_keys6_overflow();
    test_overflow_and_eviction();
    test_clamp();
    puts("test_relay_queue: PASS");
    return 0;
}
