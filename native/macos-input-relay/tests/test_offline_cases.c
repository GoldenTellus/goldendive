// SPDX-License-Identifier: MIT
// test_offline_cases.c — T1–T8 offline classification matrix assertions.

#include "gd_compat.h"
#include "gd_input_filter.h"
#include "gd_lease.h"
#include "gd_relay_queue.h"
#include "gd_tap_order.h"

#include <assert.h>
#include <stdio.h>
#include <string.h>

static gd_classify_ctx ctx(void) {
    gd_classify_ctx c;
    gd_classify_ctx_init(&c);
    c.whitelist_sender_ok = 1;
    c.foreground_pid = 1000;
    c.frontmost_window_id = 77;
    return c;
}

static gd_decision run(int32_t type, int tap, int64_t f40, int64_t f41,
                       int64_t f42, int64_t f87, gd_classify_ctx c,
                       gd_shape_reason *r, gd_event_fields *out_ev) {
    gd_event_fields ev;
    gd_event_fields_init(&ev, type);
    ev.tap_id = tap;
    ev.f40 = f40; ev.f41 = f41; ev.f42 = f42; ev.f87 = f87;
    if (type == GD_EVT_KEY_DOWN || type == GD_EVT_KEY_UP || type == GD_EVT_FLAGS_CHANGED) {
        ev.keycode = 0x00;
    }
    if (out_ev) *out_ev = ev;
    return gd_classify_event(&ev, &c, r);
}

int main(void) {
    gd_shape_reason r;
    gd_event_fields ev;

    // T1 self-process HID foreground.
    gd_classify_ctx c = ctx();
    assert(run(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, 0, 4321, 0, 0, c, &r, &ev) == GD_DECIDE_RELAY);
    assert(r == GD_SHAPE_OK);
    puts("[T1] pass");

    // T2 postToPid foreground/background keyboard/background mouse/foreground mouse.
    c = ctx();
    assert(run(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, 1000, 4321, 0, 0, c, &r, &ev) ==
           GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_DIRECTED_F40_KEYBOARD);
    assert(run(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, 2000, 4321, 0, 0, c, &r, &ev) ==
           GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_DIRECTED_F40_KEYBOARD);
    assert(run(GD_EVT_MOUSE_MOVED, GD_TAP_ANNOTATED, 2000, 4321, 0, 0, c, &r, &ev) ==
           GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_DIRECTED_F40_BACKGROUND_MOUSE);
    assert(run(GD_EVT_MOUSE_MOVED, GD_TAP_ANNOTATED, 1000, 4321, 0, 0, c, &r, &ev) ==
           GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_SAME_WINDOW_UNCONFIRMED);
    c.same_window_confirmed = 1;
    assert(run(GD_EVT_MOUSE_MOVED, GD_TAP_ANNOTATED, 1000, 4321, 0, 0, c, &r, &ev) ==
           GD_DECIDE_RELAY && r == GD_SHAPE_OK);
    puts("[T2] pass");

    // T3 SkyLight-shaped directed events (keyboard/scroll/mouse).
    c = ctx();
    assert(run(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, 2000, 4321, 0, 0, c, &r, &ev) ==
           GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_DIRECTED_F40_KEYBOARD);
    assert(run(GD_EVT_SCROLL_WHEEL, GD_TAP_ANNOTATED, 2000, 4321, 0, 0, c, &r, &ev) ==
           GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_DIRECTED_F40_BACKGROUND_MOUSE);
    assert(run(GD_EVT_MOUSE_MOVED, GD_TAP_SESSION, 2000, 4321, 0, 0, c, &r, &ev) ==
           GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_DIRECTED_F40_BACKGROUND_MOUSE);
    puts("[T3] pass");

    // T4 IME sender bypasses even whitelist + shape checks.
    c = ctx();
    c.whitelist_sender_ok = 0;
    gd_event_fields_init(&ev, GD_EVT_FLAGS_CHANGED);
    ev.tap_id = GD_TAP_SESSION; ev.f41 = 4321; ev.is_ime_sender = 1; ev.keycode = 0x38;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_UNTOUCHED && r == GD_SHAPE_IME);
    puts("[T4] pass");

    // T5 SystemDefined HID->Session normalization, Annotated excluded on macOS 14+.
    c = ctx();
    assert(run(GD_EVT_SYSTEM_DEFINED, GD_TAP_HID, 0, 4321, 0, 0, c, &r, &ev) ==
           GD_DECIDE_DEFER && r == GD_SHAPE_SYSTEM_DEFINED);
    assert(run(GD_EVT_SYSTEM_DEFINED, GD_TAP_SESSION, 0, 4321, 0, 0, c, &r, &ev) ==
           GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_SYSTEM_DEFINED);
    assert(run(GD_EVT_SYSTEM_DEFINED, GD_TAP_ANNOTATED, 0, 4321, 0, 0, c, &r, &ev) ==
           GD_DECIDE_PASS_UNTOUCHED && r == GD_SHAPE_SYSTEM_DEFINED);
    puts("[T5] pass");

    // T6 whitelist, PID reuse policy, pre-spoofed, fake directed fields, f42 tunnel.
    c = ctx();
    c.whitelist_sender_ok = 0;
    assert(run(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, 0, 5555, 0, 0, c, &r, &ev) ==
           GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_NON_WHITELISTED_SENDER);
    c = ctx();
    assert(run(GD_EVT_MOUSE_MOVED, GD_TAP_ANNOTATED, 0, 0, 0xABC, 0, c, &r, &ev) ==
           GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_PRE_SPOOFED_NO_SENDER);
    gd_event_fields_init(&ev, GD_EVT_MOUSE_MOVED);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 4321; ev.f51 = 12;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_DIRECTED_F51);
    ev.f51 = 0; ev.f91 = 12;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_DIRECTED_F91);
    ev.f91 = 0; ev.f92 = 12;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_DIRECTED_F92);
    // Tunneled VHID event: keep through HID/Session, strip at exit.
    gd_event_fields_init(&ev, GD_EVT_MOUSE_MOVED);
    ev.tap_id = GD_TAP_HID; ev.f41 = 0; ev.f87 = 0x7777; ev.f45 = 1; ev.f42 = 0xABC;
    c.is_vhid_mouse_dev = 1; c.carry_f42 = 0xABC; c.carry_f42_active = 1;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_TUNNEL_KEEP && r == GD_SHAPE_TUNNEL);
    ev.tap_id = GD_TAP_SESSION;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_TUNNEL_KEEP);
    ev.tap_id = GD_TAP_ANNOTATED;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_TUNNEL_STRIP);
    puts("[T6] pass");

    // T7 physical takeover, watchdog with 5000ms lease, offline fail-open.
    c = ctx();
    c.physical_non_vhid_event = 1;
    c.vhid_buttons_active = 1; c.vhid_mouse_dev_known = 1;
    assert(run(GD_EVT_LEFT_DOWN, GD_TAP_HID, 0, 0, 0, 0x9000, c, &r, &ev) ==
           GD_DECIDE_PHYSICAL_TAKEOVER && r == GD_SHAPE_PHYSICAL_TAKEOVER);
    c = ctx();
    c.physical_non_vhid_event = 1;
    c.vhid_kbd_active = 1; c.vhid_kbd_dev_known = 1;
    gd_event_fields_init(&ev, GD_EVT_KEY_DOWN);
    ev.tap_id = GD_TAP_HID; ev.f41 = 0; ev.f87 = 0x9001; ev.f45 = 1; ev.keycode = 53;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PHYSICAL_TAKEOVER);
    c = ctx();
    c.backend_ready = 0;
    assert(run(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, 0, 4321, 0, 0, c, &r, &ev) ==
           GD_DECIDE_OFFLINE_FAILOPEN && r == GD_SHAPE_OFFLINE);

    gd_watchdog w;
    gd_watchdog_init(&w);
    gd_watchdog_action act;
    gd_watchdog_set_held_mouse(&w, GD_HID_BTN_LEFT, 0);
    gd_lease_begin(&w, GD_LEASE_MOUSE, 5000, 0);
    gd_watchdog_tick(&w, 4000000, &act);
    assert(!act.release_mouse);
    gd_watchdog_tick(&w, 5000000, &act);
    assert(act.release_mouse);
    gd_watchdog_init(&w);
    gd_watchdog_set_held_keyboard(&w, 1, 0);
    gd_watchdog_tick(&w, 2999999, &act);
    assert(!act.release_keyboard);
    gd_watchdog_tick(&w, 3000000, &act);
    assert(act.release_keyboard);
    puts("[T7] pass");

    // T8 offline/disabled/revoked/uninstall: fail-open + tap retry/policy.
    c = ctx();
    c.backend_ready = 0;
    assert(run(GD_EVT_MOUSE_MOVED, GD_TAP_HID, 0, 4321, 0, 0, c, &r, &ev) ==
           GD_DECIDE_OFFLINE_FAILOPEN);
    gd_tap_retry_state rt;
    gd_tap_retry_init(&rt);
    gd_tap_retry_failed(&rt, 0);
    assert(!gd_tap_retry_due(&rt, 999999));
    assert(gd_tap_retry_due(&rt, 1000000));
    gd_failsafe_action fa = gd_offline_failsafe(0, 1, 1);
    assert(fa.should_reset && fa.should_pass_through);
    puts("[T8] pass");

    puts("test_offline_cases: PASS");
    return 0;
}
