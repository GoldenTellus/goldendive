// SPDX-License-Identifier: MIT
// test_f42_lease.c — f42 tunnel TTL, hold_ms lease/watchdog, takeover/offline.

#include "gd_f42_tunnel.h"
#include "gd_lease.h"
#include "gd_relay_queue.h"

#include <assert.h>
#include <stdio.h>
#include <string.h>

static void test_f42(void) {
    gd_f42_tunnel t;
    gd_f42_init(&t);
    assert(!gd_f42_active(&t, 0));
    assert(gd_f42_carry(&t) == 0);

    const uint64_t t0 = 1000000;
    gd_f42_set(&t, 0x534B5944524956LL, t0);
    assert(gd_f42_carry(&t) == 0x534B5944524956LL);
    assert(gd_f42_expire(&t) == t0 + GD_F42_TTL_USEC);
    assert(gd_f42_active(&t, t0));
    assert(gd_f42_active(&t, t0 + GD_F42_TTL_USEC - 1));
    assert(!gd_f42_active(&t, t0 + GD_F42_TTL_USEC));

    gd_f42_set(&t, 0xABC, t0);
    gd_f42_refresh(&t, t0 + 1000000);
    assert(gd_f42_expire(&t) == t0 + 1000000 + GD_F42_TTL_USEC);
    gd_f42_refresh(&t, t0 + 1000000 + GD_F42_TTL_USEC); // at expiry: no refresh
    assert(gd_f42_expire(&t) == t0 + 1000000 + GD_F42_TTL_USEC);

    gd_f42_set(&t, 0xABC, t0);
    gd_f42_rearm_for_watchdog(&t, t0 + 1000000);
    assert(gd_f42_expire(&t) == t0 + 1000000 + GD_F42_WATCHDOG_TTL_USEC);
    assert(gd_f42_active(&t, t0 + 1000000 + GD_F42_WATCHDOG_TTL_USEC - 1));
    assert(!gd_f42_active(&t, t0 + 1000000 + GD_F42_WATCHDOG_TTL_USEC));

    gd_f42_set(&t, 0xABC, t0);
    assert(gd_f42_should_stamp(&t, t0 + 1, 0, 1, 1) == 1);
    assert(gd_f42_should_stamp(&t, t0 + 1, 0, 1, 2) == 1);
    assert(gd_f42_should_stamp(&t, t0 + 1, 0, 1, 3) == 0); // exit tap never stamps
    assert(gd_f42_should_stamp(&t, t0 + 1, 0, 0, 1) == 0); // non-VHID
    assert(gd_f42_should_stamp(&t, t0 + 1, 0x99, 1, 1) == 0); // already tagged
    assert(gd_f42_should_stamp(&t, t0 + GD_F42_TTL_USEC, 0, 1, 1) == 0); // expired

    int64_t f101 = 0x102;
    int64_t f42 = 0;
    gd_f42_apply_fields(&f101, &f42, 0xDEAD);
    assert(f42 == 0xDEAD && (f101 & 0x02) == 0 && (f101 & 0x100) == 0x100);

    gd_f42_set(&t, 0, t0);
    assert(gd_f42_carry(&t) == 0 && gd_f42_expire(&t) == 0);
    gd_f42_set(&t, 0x55, t0);
    gd_f42_clear(&t);
    assert(!gd_f42_active(&t, t0));
    puts("[PASS] f42 tunnel TTL/refresh/watchdog/stamp/apply");
}

static void test_watchdog(void) {
    assert(gd_hold_ms_clamp(-5) == 0);
    assert(gd_hold_ms_clamp(0) == 0);
    assert(gd_hold_ms_clamp(5000) == 5000);
    assert(gd_hold_ms_clamp(9999) == 5000);

    gd_watchdog w;
    gd_watchdog_init(&w);
    gd_watchdog_action act;
    gd_watchdog_set_held_mouse(&w, GD_HID_BTN_LEFT, 1000);
    gd_watchdog_tick(&w, 1000 + GD_MOUSE_WATCHDOG_USEC - 1, &act);
    assert(!act.release_mouse && w.buttons_mask == GD_HID_BTN_LEFT);
    gd_watchdog_tick(&w, 1000 + GD_MOUSE_WATCHDOG_USEC, &act);
    assert(act.release_mouse && w.buttons_mask == 0);

    gd_watchdog_init(&w);
    gd_watchdog_set_held_keyboard(&w, 1, 1000);
    gd_watchdog_tick(&w, 1000 + GD_KEYBOARD_WATCHDOG_USEC - 1, &act);
    assert(!act.release_keyboard && w.kbd_held == 1);
    gd_watchdog_tick(&w, 1000 + GD_KEYBOARD_WATCHDOG_USEC, &act);
    assert(act.release_keyboard && w.kbd_held == 0);

    // Default watchdog still applies when lease is shorter than threshold.
    gd_watchdog_init(&w);
    gd_watchdog_set_held_mouse(&w, GD_HID_BTN_LEFT, 1000);
    gd_lease_begin(&w, GD_LEASE_MOUSE, 500, 1000);
    gd_watchdog_tick(&w, 1000 + 1000000, &act);
    assert(!act.release_mouse); // 1.0s < 1.5s default watchdog
    gd_watchdog_tick(&w, 1000 + GD_MOUSE_WATCHDOG_USEC, &act);
    assert(act.release_mouse);

    // Explicit 5000ms lease covers mouse beyond 1.5s, up to 5s.
    gd_watchdog_init(&w);
    gd_watchdog_set_held_mouse(&w, GD_HID_BTN_LEFT, 0);
    gd_lease_begin(&w, GD_LEASE_MOUSE, 5000, 0);
    assert(gd_lease_active(&w, GD_LEASE_MOUSE, 4999999));
    assert(gd_watchdog_deadline(&w, GD_LEASE_MOUSE) == 5000000);
    gd_watchdog_tick(&w, 2000000, &act);
    assert(!act.release_mouse);
    gd_watchdog_tick(&w, 4999999, &act);
    assert(!act.release_mouse);
    gd_watchdog_tick(&w, 5000000, &act);
    assert(act.release_mouse && w.lease_kind == GD_LEASE_NONE);

    // Lease renewal cannot exceed start + 5000ms.
    gd_watchdog_init(&w);
    gd_watchdog_set_held_mouse(&w, GD_HID_BTN_LEFT, 0);
    gd_lease_begin(&w, GD_LEASE_MOUSE, 2000, 0);
    assert(gd_lease_expire(&w) == 2000000);
    assert(gd_lease_renew(&w, GD_LEASE_MOUSE, 5000, 1000000) == 5000000);
    assert(gd_lease_renew(&w, GD_LEASE_MOUSE, 5000, 6000000) == 5000000);
    gd_watchdog_tick(&w, 4999999, &act);
    assert(!act.release_mouse);
    gd_watchdog_tick(&w, 5000000, &act);
    assert(act.release_mouse);

    // 0ms lease keeps default watchdog; mismatched lease kind ignored.
    gd_watchdog_init(&w);
    gd_watchdog_set_held_keyboard(&w, 1, 0);
    gd_lease_begin(&w, GD_LEASE_KEYBOARD, 0, 0);
    assert(w.lease_kind == GD_LEASE_NONE);
    assert(gd_watchdog_deadline(&w, GD_LEASE_KEYBOARD) == GD_KEYBOARD_WATCHDOG_USEC);
    gd_lease_begin(&w, GD_LEASE_KEYBOARD, 5000, 0);
    assert(gd_watchdog_deadline(&w, GD_LEASE_KEYBOARD) == 5000000);
    gd_lease_end(&w, GD_LEASE_KEYBOARD);
    assert(!gd_lease_active(&w, GD_LEASE_KEYBOARD, 1));
    assert(gd_watchdog_deadline(&w, GD_LEASE_KEYBOARD) == GD_KEYBOARD_WATCHDOG_USEC);

    // Recovery reset propagates until confirmed.
    w.recovery_reset = 1;
    gd_watchdog_tick(&w, 1, &act);
    assert(act.recovery_reset == 1);
    gd_watchdog_clear_recovery(&w);
    gd_watchdog_tick(&w, 1, &act);
    assert(act.recovery_reset == 0);

    // Setting held=0 clears matching lease.
    gd_watchdog_init(&w);
    gd_lease_begin(&w, GD_LEASE_MOUSE, 3000, 0);
    gd_watchdog_set_held_mouse(&w, 0, 1000);
    assert(w.lease_kind == GD_LEASE_NONE);
    puts("[PASS] lease/watchdog");
}

static void test_failsafe(void) {
    assert(gd_physical_takeover_needed(1, 1, 1, 1, 0) == 1);  // left down
    assert(gd_physical_takeover_needed(1, 1, 1, 4, 0) == 1);  // right up
    assert(gd_physical_takeover_needed(1, 1, 1, 10, 53) == 1); // Esc down
    assert(gd_physical_takeover_needed(1, 1, 1, 10, 0) == 0);  // other key
    assert(gd_physical_takeover_needed(1, 1, 1, 11, 53) == 0); // Esc up not needed
    assert(gd_physical_takeover_needed(0, 1, 1, 10, 53) == 0); // not physical
    assert(gd_physical_takeover_needed(1, 0, 1, 10, 53) == 0); // no held state
    assert(gd_physical_takeover_needed(1, 1, 0, 10, 53) == 0); // unknown device id

    gd_failsafe_action a = gd_offline_failsafe(0, 1, 0);
    assert(a.should_reset == 1 && a.should_pass_through == 1);
    a = gd_offline_failsafe(0, 0, 0);
    assert(a.should_reset == 0 && a.should_pass_through == 1);
    a = gd_offline_failsafe(1, 1, 1);
    assert(a.should_reset == 0 && a.should_pass_through == 1);
    puts("[PASS] physical takeover + offline fail-open");
}

int main(void) {
    test_f42();
    test_watchdog();
    test_failsafe();
    puts("test_f42_lease: PASS");
    return 0;
}
