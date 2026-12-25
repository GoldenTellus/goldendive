// SPDX-License-Identifier: MIT
// probe_matrix_offline.c — offline classifier, pure-logic and identity rows
// for the T1–T8 visibility matrix.

#include "probe_matrix.h"
#include "gd_ime_cache.h"
#include "gd_lease.h"
#include "gd_relay_queue.h"
#include "gd_sender_identity.h"
#include "gd_tap_order.h"

#include <string.h>

static gd_classify_ctx base_ctx(void) {
    gd_classify_ctx c;
    gd_classify_ctx_init(&c);
    c.whitelist_sender_ok = 1;
    c.foreground_pid = 7000;
    c.frontmost_window_id = 900;
    c.frontmost_window_id = 900;
    return c;
}

static matrix_row *add_classified(matrix_ctx *ctx, const char *id,
                                  const char *scenario, const char *path,
                                  const gd_event_fields *ev,
                                  const gd_classify_ctx *cctx,
                                  gd_decision expect_d,
                                  gd_shape_reason expect_r) {
    matrix_row *r = matrix_add_row(ctx, id, scenario, path);
    if (!r) return NULL;
    row_set_expected(r, expect_d, expect_r);
    row_set_offline(r, ev, cctx);
    return r;
}

static void build_t1_t2(matrix_ctx *ctx) {
    gd_event_fields ev;
    gd_classify_ctx c = base_ctx();
    gd_event_fields_init(&ev, GD_EVT_KEY_DOWN);
    ev.tap_id = GD_TAP_ANNOTATED;
    ev.f41 = 4242;
    ev.keycode = 0x00;
    add_classified(ctx, "T1", "self_process_hid_foreground", "cgevent.hid",
                   &ev, &c, GD_DECIDE_RELAY, GD_SHAPE_OK);

    gd_event_fields_init(&ev, GD_EVT_KEY_DOWN);
    ev.tap_id = GD_TAP_ANNOTATED;
    ev.f41 = 4242; ev.f40 = 7000; ev.keycode = 0x00;
    add_classified(ctx, "T2.fg_keyboard", "postToPid_foreground_keyboard",
                   "cgevent.postToPid", &ev, &c,
                   GD_DECIDE_PASS_NORMALIZE, GD_SHAPE_DIRECTED_F40_KEYBOARD);
    ev.f40 = 8000;
    add_classified(ctx, "T2.bg_keyboard", "postToPid_background_keyboard",
                   "cgevent.postToPid", &ev, &c,
                   GD_DECIDE_PASS_NORMALIZE, GD_SHAPE_DIRECTED_F40_KEYBOARD);

    gd_event_fields_init(&ev, GD_EVT_MOUSE_MOVED);
    ev.tap_id = GD_TAP_ANNOTATED;
    ev.f41 = 4242; ev.f40 = 8000; ev.f91 = 900; ev.f92 = 900;
    add_classified(ctx, "T2.bg_mouse", "postToPid_background_mouse",
                   "cgevent.postToPid", &ev, &c,
                   GD_DECIDE_PASS_NORMALIZE, GD_SHAPE_DIRECTED_F40_BACKGROUND_MOUSE);
    ev.f40 = 7000;
    c.same_window_confirmed = 1;
    add_classified(ctx, "T2.fg_mouse", "postToPid_foreground_same_window_mouse",
                   "cgevent.postToPid", &ev, &c, GD_DECIDE_RELAY, GD_SHAPE_OK);
    row_note(matrix_find_row(ctx, "T2.fg_mouse"),
             "allowed only when target pid == foreground and same-window confirmed");
    c.same_window_confirmed = 0;
    add_classified(ctx, "T2.fg_mouse_unconfirmed",
                   "postToPid_foreground_mouse_unconfirmed", "cgevent.postToPid",
                   &ev, &c, GD_DECIDE_PASS_NORMALIZE,
                   GD_SHAPE_SAME_WINDOW_UNCONFIRMED);
}

static void build_t3_t5(matrix_ctx *ctx) {
    gd_event_fields ev;
    gd_classify_ctx c = base_ctx();
    gd_event_fields_init(&ev, GD_EVT_KEY_DOWN);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 4242; ev.f40 = 8000; ev.keycode = 0x00;
    add_classified(ctx, "T3.skylight_keyboard", "skylight_keyboard",
                   "skylight.keyboard", &ev, &c,
                   GD_DECIDE_PASS_NORMALIZE, GD_SHAPE_DIRECTED_F40_KEYBOARD);
    gd_event_fields_init(&ev, GD_EVT_MOUSE_MOVED);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 4242; ev.f40 = 8000;
    add_classified(ctx, "T3.skylight_mouse", "skylight_mouse",
                   "skylight.mouse", &ev, &c,
                   GD_DECIDE_PASS_NORMALIZE, GD_SHAPE_DIRECTED_F40_BACKGROUND_MOUSE);
    gd_event_fields_init(&ev, GD_EVT_SCROLL_WHEEL);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 4242; ev.f40 = 8000;
    add_classified(ctx, "T3.skylight_scroll", "skylight_scroll",
                   "skylight.scroll", &ev, &c,
                   GD_DECIDE_PASS_NORMALIZE, GD_SHAPE_DIRECTED_F40_BACKGROUND_MOUSE);
    matrix_row *slps = matrix_add_row(ctx, "T3.slps", "slps_record", "slps.record");
    row_set_status(slps, "classified");
    row_note(slps, "non-CGEvent SLPS record; expected invisible to CGEvent taps (degraded.slps)");

    gd_classify_ctx sysc = base_ctx();
    gd_event_fields_init(&ev, GD_EVT_SYSTEM_DEFINED);
    ev.tap_id = GD_TAP_HID; ev.f41 = 4242;
    add_classified(ctx, "T5.hid", "systemDefined_hid", "cgevent.systemDefined",
                   &ev, &sysc, GD_DECIDE_DEFER, GD_SHAPE_SYSTEM_DEFINED);
    ev.tap_id = GD_TAP_SESSION;
    add_classified(ctx, "T5.session", "systemDefined_session", "cgevent.systemDefined",
                   &ev, &sysc, GD_DECIDE_PASS_NORMALIZE, GD_SHAPE_SYSTEM_DEFINED);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f40 = 7000;
    add_classified(ctx, "T5.annotated", "systemDefined_annotated", "cgevent.systemDefined",
                   &ev, &sysc, GD_DECIDE_PASS_UNTOUCHED, GD_SHAPE_SYSTEM_DEFINED);
    add_classified(ctx, "T5.postpid", "systemDefined_postToPid", "cgevent.systemDefined",
                   &ev, &sysc, GD_DECIDE_PASS_UNTOUCHED, GD_SHAPE_SYSTEM_DEFINED);
}

static void build_t4_t6(matrix_ctx *ctx) {
    gd_event_fields ev;
    gd_classify_ctx c = base_ctx();
    gd_event_fields_init(&ev, GD_EVT_KEY_DOWN);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 4242; ev.keycode = 0x00;
    ev.is_ime_sender = 1;
    add_classified(ctx, "T4.ime", "ime_sender_bypass", "ime.note", &ev, &c,
                   GD_DECIDE_PASS_UNTOUCHED, GD_SHAPE_IME);
    row_note(matrix_find_row(ctx, "T4.ime"),
             "IME event passes untouched before whitelist/shape checks");

    gd_classify_ctx imec = base_ctx();
    gd_ime_cache cache;
    gd_ime_cache_init(&cache);
    int hit = -1;
    int ok = gd_ime_cache_put(&cache, 100, 123, 456, 1) == 0 &&
             gd_ime_cache_get(&cache, 100, 123, 456, &hit) == 1 && hit == 1 &&
             gd_ime_cache_get(&cache, 100, 123, 457, &hit) == 0;
    (void)imec;
    matrix_row *r4c = matrix_add_row(ctx, "T4.ime_cache", "ime_pid_start_cache",
                                     "ime.cache");
    row_set_status(r4c, ok ? "pass" : "fail");
    row_note(r4c, "PID reuse changes start time => cache miss");

    gd_classify_ctx noc = base_ctx();
    noc.whitelist_sender_ok = 0;
    gd_event_fields_init(&ev, GD_EVT_KEY_DOWN);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 5555; ev.keycode = 0x00;
    add_classified(ctx, "T6.non_whitelisted", "non_whitelisted_sender",
                   "cgevent.hid", &ev, &noc,
                   GD_DECIDE_PASS_NORMALIZE, GD_SHAPE_NON_WHITELISTED_SENDER);
    gd_event_fields_init(&ev, GD_EVT_MOUSE_MOVED);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 0; ev.f87 = 0; ev.f42 = 0xABC;
    add_classified(ctx, "T6.pre_spoofed", "pre_spoofed_f41_0_f87_0",
                   "cgevent.hid", &ev, &c,
                   GD_DECIDE_PASS_NORMALIZE, GD_SHAPE_PRE_SPOOFED_NO_SENDER);
    gd_event_fields_init(&ev, GD_EVT_KEY_DOWN);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 4242; ev.f40 = 8000; ev.keycode = 0x00;
    add_classified(ctx, "T6.fake_f40_keyboard", "fake_f40_keyboard",
                   "cgevent.postToPid", &ev, &c,
                   GD_DECIDE_PASS_NORMALIZE, GD_SHAPE_DIRECTED_F40_KEYBOARD);
    gd_event_fields_init(&ev, GD_EVT_MOUSE_MOVED);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 4242; ev.f51 = 123;
    add_classified(ctx, "T6.fake_f51", "fake_directed_f51", "cgevent.hid",
                   &ev, &c, GD_DECIDE_PASS_NORMALIZE, GD_SHAPE_DIRECTED_F51);
    gd_event_fields_init(&ev, GD_EVT_MOUSE_MOVED);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 4242; ev.f91 = 900;
    add_classified(ctx, "T6.fake_f91", "fake_directed_f91", "cgevent.hid",
                   &ev, &c, GD_DECIDE_PASS_NORMALIZE, GD_SHAPE_DIRECTED_F91);
    gd_event_fields_init(&ev, GD_EVT_MOUSE_MOVED);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 4242; ev.f92 = 900;
    add_classified(ctx, "T6.fake_f92", "fake_directed_f92", "cgevent.hid",
                   &ev, &c, GD_DECIDE_PASS_NORMALIZE, GD_SHAPE_DIRECTED_F92);
    gd_event_fields_init(&ev, GD_EVT_MOUSE_MOVED);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 4242; ev.f40 = 8000;
    add_classified(ctx, "T6.fake_f40_mouse_bg", "fake_f40_background_mouse",
                   "cgevent.postToPid", &ev, &c,
                   GD_DECIDE_PASS_NORMALIZE, GD_SHAPE_DIRECTED_F40_BACKGROUND_MOUSE);
    ev.f40 = 7000;
    gd_classify_ctx same = base_ctx();
    same.same_window_confirmed = 1;
    add_classified(ctx, "T6.fake_f40_mouse_fg_same_window",
                   "fake_f40_foreground_same_window_mouse", "cgevent.postToPid",
                   &ev, &same, GD_DECIDE_RELAY, GD_SHAPE_OK);
    gd_event_fields_init(&ev, GD_EVT_MOUSE_MOVED);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 0; ev.f87 = 0x7777; ev.f45 = 1;
    ev.f42 = 0xABC;
    gd_classify_ctx tun = base_ctx();
    tun.is_vhid_mouse_dev = 1; tun.carry_f42 = 0xABC; tun.carry_f42_active = 1;
    add_classified(ctx, "T6.f42_tunnel_exit", "f42_tunnel_exit_strip",
                   "cgevent.hid", &ev, &tun,
                   GD_DECIDE_TUNNEL_STRIP, GD_SHAPE_TUNNEL);
}


void matrix_build_offline(matrix_ctx *ctx) {
    build_t1_t2(ctx);
    build_t3_t5(ctx);
    build_t4_t6(ctx);
}
