// SPDX-License-Identifier: MIT
// test_tap_order.c — tap ordering/foreign detection, own listen-only taps,
// reseat limiter, five-tap policy, generations and retry state.

#include "gd_event.h"
#include "gd_tap_order.h"

#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static gd_tap_info ti(uint32_t id, int point, uint32_t opts, uint64_t mask,
                      pid_t pid, int enabled) {
    gd_tap_info t;
    memset(&t, 0, sizeof(t));
    t.event_tap_id = id;
    t.tap_point = point;
    t.options = opts;
    t.events_of_interest = mask;
    t.tapping_pid = pid;
    t.process_being_tapped = 0;
    t.enabled = enabled;
    return t;
}

static void test_foreign_detection(void) {
    const pid_t me = 100;
    const int point = 0; // kCGHIDEventTap
    const uint64_t mask = 1ULL << GD_EVT_KEY_DOWN;
    gd_tap_info list[5];
    list[0] = ti(1, point, 0, mask, 200, 1);   // foreign newer
    list[1] = ti(2, point, 0, mask, me, 1);    // own active
    list[2] = ti(3, point, 0, mask, 300, 1);   // foreign older
    list[3] = ti(4, point, 0, mask, 400, 1);
    list[4] = ti(5, point, 0, mask, 500, 1);
    assert(gd_tap_list_has_newer_foreign(list, 5, me, point, mask, NULL) == 1);

    // Foreign older than our active tap does not require reseat.
    gd_tap_info older[2];
    older[0] = ti(2, point, 0, mask, me, 1);
    older[1] = ti(3, point, 0, mask, 300, 1);
    assert(gd_tap_list_has_newer_foreign(older, 2, me, point, mask, NULL) == 0);

    // Disabled / per-process / other tap point / non-overlapping foreign taps ignored.
    gd_tap_info ign[5];
    ign[0] = ti(1, point, 0, mask, 200, 0);
    ign[1] = ti(2, point, 0, mask, 200, 1); ign[1].process_being_tapped = 42;
    ign[2] = ti(3, 1, 0, mask, 200, 1);
    ign[3] = ti(4, point, 0, 1ULL << GD_EVT_MOUSE_MOVED, 200, 1);
    ign[4] = ti(5, point, 0, mask, me, 1);
    assert(gd_tap_list_has_newer_foreign(ign, 5, me, point, mask, NULL) == 0);

    // Registered own listen-only tap with same mask/point does not end scan or reseat.
    gd_own_tap_registry reg;
    gd_own_tap_registry_init(&reg);
    gd_own_tap own;
    memset(&own, 0, sizeof(own));
    own.tap_id = 6; own.tap_point = point; own.mask = mask;
    own.pid = me; own.listen_only = 1;
    assert(gd_own_tap_registry_add(&reg, &own) == 0);
    gd_tap_info with_listen[3];
    with_listen[0] = ti(6, point, 1, mask, me, 1); // own listen-only
    with_listen[1] = ti(7, point, 0, mask, me, 1); // own active
    with_listen[2] = ti(8, point, 0, mask, 200, 1); // foreign older
    assert(gd_tap_list_has_newer_foreign(with_listen, 3, me, point, mask, &reg) == 0);
    assert(gd_own_tap_registry_contains(&reg, &with_listen[0]) == 1);

    // Foreign newer before our listen-only + active still requires reseat.
    gd_tap_info mixed[3];
    mixed[0] = ti(9, point, 0, mask, 200, 1);
    mixed[1] = ti(6, point, 1, mask, me, 1);
    mixed[2] = ti(7, point, 0, mask, me, 1);
    assert(gd_tap_list_has_newer_foreign(mixed, 3, me, point, mask, &reg) == 1);

    // ignore_any_same_pid_listen_only covers dynamically created probe taps.
    gd_own_tap_registry reg2;
    gd_own_tap_registry_init(&reg2);
    reg2.ignore_any_same_pid_listen_only = 1;
    pid_t self = getpid();
    gd_tap_info dyn[2];
    dyn[0] = ti(10, point, 1, mask, self, 1);
    dyn[1] = ti(11, point, 0, mask, self, 1);
    assert(gd_tap_list_has_newer_foreign(dyn, 2, self, point, mask, &reg2) == 0);
    puts("[PASS] foreign tap detection + own listen-only registry");
}

static void test_limiter(void) {
    gd_tap_reseat_limiter lim;
    gd_tap_reseat_limiter_init(&lim);
    assert(gd_tap_reseat_limiter_allow(&lim, 1000000) == 1);
    assert(gd_tap_reseat_limiter_allow(&lim, 1050000) == 0); // <100ms gap
    uint64_t t = 1100000;
    for (int i = 0; i < GD_TAP_RESEAT_BURST_MAX - 1; i++) {
        assert(gd_tap_reseat_limiter_allow(&lim, t) == 1);
        t += GD_TAP_RESEAT_MIN_GAP_USEC;
    }
    // 8 allowed in window; next within window triggers 2s backoff.
    assert(gd_tap_reseat_limiter_allow(&lim, t) == 0);
    uint64_t denied_at = t;
    assert(gd_tap_reseat_limiter_allow(&lim, denied_at + GD_TAP_RESEAT_BACKOFF_USEC - 1) == 0);
    assert(gd_tap_reseat_limiter_allow(&lim, denied_at + GD_TAP_RESEAT_BACKOFF_USEC) == 1);
    puts("[PASS] reseat limiter (100ms / 2s burst 8 / 2s backoff)");
}

static void test_policy(void) {
    assert(gd_tap_five_set_complete(GD_TAP_BIT_ALL) == 1);
    assert(gd_tap_five_set_complete(GD_TAP_BIT_ALL & ~GD_TAP_BIT_ANNOTATED) == 0);
    assert(gd_tap_five_set_complete(0) == 0);
    assert(gd_tap_health_interval_ms(1, 1) == 5000);
    assert(gd_tap_health_interval_ms(1, 0) == 1000);
    assert(gd_tap_health_interval_ms(0, 1) == 1000);
    assert(gd_tap_disabled_requires_rebuild(1) == 0);
    assert(gd_tap_disabled_requires_rebuild(0) == 1);

    gd_tap_generations g;
    gd_tap_generations_init(&g);
    assert(gd_tap_generation_is_current(&g, GD_TAP_HID, 1));
    uint64_t next = gd_tap_generation_bump(&g.hid_gen);
    assert(next == 2 && gd_tap_generation_is_current(&g, GD_TAP_HID, 2));
    assert(!gd_tap_generation_is_current(&g, GD_TAP_HID, 1));
    assert(gd_tap_generation_is_current(&g, GD_TAP_SESSION, 99));
    next = gd_tap_generation_bump(&g.annotated_gen);
    assert(next == 2 && !gd_tap_generation_is_current(&g, GD_TAP_ANNOTATED, 1));

    gd_tap_retry_state r;
    gd_tap_retry_init(&r);
    assert(gd_tap_retry_due(&r, 0) == 1);
    gd_tap_retry_failed(&r, 1000);
    assert(r.consecutive_failures == 1);
    assert(gd_tap_retry_due(&r, 1000) == 0);
    assert(gd_tap_retry_due(&r, 1000999) == 0);
    assert(gd_tap_retry_due(&r, 1001000) == 1);
    gd_tap_retry_failed(&r, 2000000);
    assert(r.consecutive_failures == 2);
    gd_tap_retry_succeeded(&r);
    assert(r.consecutive_failures == 0 && gd_tap_retry_due(&r, 2000000) == 1);
    puts("[PASS] five-tap policy, generations, retry");
}

int main(void) {
    test_foreign_detection();
    test_limiter();
    test_policy();
    puts("test_tap_order: PASS");
    return 0;
}
