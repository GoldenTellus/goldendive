// SPDX-License-Identifier: MIT
// test_filter_classify.c — pure unit tests: IME path, sender whitelist,
// event-shape classifier, SystemDefined policy, exit assertions/compat.

#include "gd_compat.h"
#include "gd_degraded.h"
#include "gd_ime_cache.h"
#include "gd_input_filter.h"

#include <assert.h>
#include <stdio.h>
#include <string.h>

static gd_classify_ctx base_ctx(void) {
    gd_classify_ctx c;
    gd_classify_ctx_init(&c);
    c.whitelist_sender_ok = 1;
    c.foreground_pid = 7000;
    c.frontmost_window_id = 900;
    return c;
}

static gd_event_fields key_ev(int32_t type, int tap) {
    gd_event_fields ev;
    gd_event_fields_init(&ev, type);
    ev.tap_id = tap;
    ev.f41 = 4242;
    ev.keycode = 0x00;
    return ev;
}
static void test_ime_path(void) {
    assert(gd_is_input_method_path("/System/Library/Input Methods/SCIM.app/Contents/MacOS/SCIM"));
    assert(gd_is_input_method_path("/Library/Input Methods/Foo.app/Contents/MacOS/Foo"));
    assert(gd_is_input_method_path("/Users/alice/Library/Input Methods/Bar.app/Contents/MacOS/Bar"));
    assert(!gd_is_input_method_path("/Library/Input Methods/"));
    assert(!gd_is_input_method_path("/Users/alice/Library/Input Methods/"));
    assert(!gd_is_input_method_path("/Applications/Safari.app/Contents/MacOS/Safari"));
    assert(!gd_is_input_method_path("/Library/Input Methods/../evil"));
    assert(!gd_is_input_method_path("/System/Library/Input Methods/.."));
    assert(!gd_is_input_method_path(""));
    assert(!gd_is_input_method_path(NULL));
    puts("[PASS] IME path filter");
}
static void test_whitelist(void) {
    gd_sender_whitelist wl;
    gd_whitelist_init(&wl, 0);
    assert(wl.systemwide_opt_in == 0);
    gd_sender_identity a;
    memset(&a, 0, sizeof(a));
    a.pid = 500; a.start_sec = 1000; a.start_usec = 7;
    strcpy(a.identifier, "com.goldendive.app");
    strcpy(a.team_id, "TEAM123");
    a.identity_flags = GD_IDENTITY_FLAG_VALID_SIGNATURE |
                       GD_SENDER_REQUIRE_VALID_SIGNATURE |
                       GD_SENDER_REQUIRE_TEAM_ID;
    assert(gd_sender_identity_valid(&a));
    assert(gd_whitelist_add(&wl, &a) == 0);
    assert(gd_whitelist_matches(&wl, &a));

    gd_sender_identity b = a;
    b.pid = 501; assert(!gd_whitelist_matches(&wl, &b));
    b = a; b.start_sec = 1001; assert(!gd_whitelist_matches(&wl, &b));
    b = a; b.start_usec = 8; assert(!gd_whitelist_matches(&wl, &b));
    b = a; strcpy(b.identifier, "com.goldendive.app.evil"); assert(!gd_whitelist_matches(&wl, &b));
    b = a; b.team_id[0] = '\0'; assert(!gd_whitelist_matches(&wl, &b));
    b = a; strcpy(b.team_id, "OTHERTEAM"); assert(!gd_whitelist_matches(&wl, &b));
    b = a; b.identity_flags = GD_SENDER_REQUIRE_VALID_SIGNATURE | GD_SENDER_REQUIRE_TEAM_ID;
    assert(!gd_whitelist_matches(&wl, &b)); // candidate lacks VALID_SIGNATURE

    // Team not required but signature required.
    gd_sender_whitelist wl2;
    gd_whitelist_init(&wl2, 0);
    gd_sender_identity c = a;
    c.team_id[0] = '\0';
    c.identity_flags = GD_SENDER_REQUIRE_VALID_SIGNATURE;
    assert(gd_whitelist_add(&wl2, &c) == 0);
    gd_sender_identity d = c;
    d.team_id[0] = '\0';
    d.identity_flags = GD_IDENTITY_FLAG_VALID_SIGNATURE;
    assert(gd_whitelist_matches(&wl2, &d)); // team not required, signature present
    d.identity_flags = 0;
    assert(!gd_whitelist_matches(&wl2, &d));

    // Invalid entries and ad-hoc/team inconsistency.
    gd_sender_identity bad;
    memset(&bad, 0, sizeof(bad));
    assert(!gd_sender_identity_valid(&bad));
    bad.pid = 1; bad.start_sec = 1; strcpy(bad.identifier, "x");
    bad.identity_flags = GD_IDENTITY_FLAG_ADHOC;
    strcpy(bad.team_id, "TEAM");
    assert(gd_whitelist_add(&wl, &bad) != 0);
    puts("[PASS] sender whitelist");
}
static void test_shape_relay(void) {
    gd_classify_ctx c = base_ctx();
    gd_event_fields ev = key_ev(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED);
    gd_shape_reason r;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_RELAY && r == GD_SHAPE_OK);

    ev.tap_id = GD_TAP_HID; ev.f41 = 0; ev.f87 = 0x1234; ev.f45 = 1;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_UNTOUCHED && r == GD_SHAPE_PHYSICAL_DEVICE);

    // Retired generation is always untouched.
    c.tap_generation_current = 0;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_UNTOUCHED && r == GD_SHAPE_RETIRED_GENERATION);
    c.tap_generation_current = 1;
    puts("[PASS] physical/retired fast paths");
}
static void test_shape_boundaries(void) {
    gd_classify_ctx c = base_ctx();
    gd_shape_reason r;
    gd_event_fields ev = key_ev(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED);

    c.whitelist_sender_ok = 0;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE &&
           r == GD_SHAPE_NON_WHITELISTED_SENDER);
    c.whitelist_sender_ok = 1;

    // Pre-spoofed f41==0 && f87==0 must no longer relay.
    gd_event_fields_init(&ev, GD_EVT_MOUSE_MOVED);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f42 = 0xABC;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE &&
           r == GD_SHAPE_PRE_SPOOFED_NO_SENDER);

    // IME bypass precedes whitelist and offline.
    ev = key_ev(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED);
    ev.is_ime_sender = 1;
    c.whitelist_sender_ok = 0; c.backend_ready = 0;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_UNTOUCHED && r == GD_SHAPE_IME);
    c = base_ctx();

    // Offline fail-open.
    c.backend_ready = 0;
    ev = key_ev(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED);
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_OFFLINE_FAILOPEN && r == GD_SHAPE_OFFLINE);
    c = base_ctx();

    // SystemDefined policy (macOS 14+ excludes from Annotated).
    ev = key_ev(GD_EVT_SYSTEM_DEFINED, GD_TAP_HID);
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_DEFER && r == GD_SHAPE_SYSTEM_DEFINED);
    ev.tap_id = GD_TAP_SESSION;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_SYSTEM_DEFINED);
    ev.tap_id = GD_TAP_ANNOTATED;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_UNTOUCHED && r == GD_SHAPE_SYSTEM_DEFINED);
    c.macos_excludes_sysdef_annotated = 0;
    ev.tap_id = GD_TAP_HID;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_DEFER);
    ev.tap_id = GD_TAP_SESSION;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_DEFER);
    ev.tap_id = GD_TAP_ANNOTATED;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE);
    c = base_ctx();

    // Directed fields / PostToPid rules.
    ev = key_ev(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED);
    ev.f40 = 7000;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE &&
           r == GD_SHAPE_DIRECTED_F40_KEYBOARD);
    ev = key_ev(GD_EVT_MOUSE_MOVED, GD_TAP_ANNOTATED);
    ev.f40 = 8000;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE &&
           r == GD_SHAPE_DIRECTED_F40_BACKGROUND_MOUSE);
    ev.f40 = 7000;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE &&
           r == GD_SHAPE_SAME_WINDOW_UNCONFIRMED);
    c.same_window_confirmed = 1;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_RELAY && r == GD_SHAPE_OK);
    c.same_window_confirmed = 0;
    ev = key_ev(GD_EVT_MOUSE_MOVED, GD_TAP_ANNOTATED); ev.f51 = 9;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_DIRECTED_F51);
    ev = key_ev(GD_EVT_MOUSE_MOVED, GD_TAP_ANNOTATED); ev.f91 = 9;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_DIRECTED_F91);
    ev = key_ev(GD_EVT_MOUSE_MOVED, GD_TAP_ANNOTATED); ev.f92 = 9;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_DIRECTED_F92);

    // Unicode / unmapped / helper no-op.
    ev = key_ev(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED); ev.is_pure_unicode = 1;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_UNICODE);
    ev = key_ev(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED); ev.keycode = 0x7F;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_NORMALIZE && r == GD_SHAPE_UNMAPPED_KEY);
    c.noop_flags_changed = 1;
    ev = key_ev(GD_EVT_FLAGS_CHANGED, GD_TAP_ANNOTATED); ev.keycode = 0x38;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_HELPER_NOOP && r == GD_SHAPE_HELPER_NOOP);
    c = base_ctx();
    c.zero_delta_scroll = 1;
    ev = key_ev(GD_EVT_SCROLL_WHEEL, GD_TAP_ANNOTATED);
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_HELPER_NOOP && r == GD_SHAPE_HELPER_NOOP);
    puts("[PASS] classifier boundaries");
}
static void test_shape_tunnel_takeover(void) {
    gd_classify_ctx c = base_ctx();
    gd_shape_reason r;
    gd_event_fields ev = key_ev(GD_EVT_MOUSE_MOVED, GD_TAP_HID);
    ev.f41 = 0; ev.f87 = 0x7777; ev.f45 = 1; ev.f42 = 0xABC;
    c.is_vhid_mouse_dev = 1; c.carry_f42 = 0xABC; c.carry_f42_active = 1;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_TUNNEL_KEEP && r == GD_SHAPE_TUNNEL);
    ev.tap_id = GD_TAP_SESSION_TAIL;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_TUNNEL_STRIP && r == GD_SHAPE_TUNNEL);
    ev.tap_id = GD_TAP_ANNOTATED;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_TUNNEL_STRIP && r == GD_SHAPE_TUNNEL);

    // VHID event with f45 != 1 gets normalized/tunnel-kept (future resilience).
    ev = key_ev(GD_EVT_MOUSE_MOVED, GD_TAP_HID);
    ev.f41 = 0; ev.f87 = 0x7777; ev.f42 = 0; ev.f45 = 2;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_TUNNEL_KEEP && r == GD_SHAPE_TUNNEL);

    // Physical takeover: mouse button while VHID held; Esc while VHID kbd held.
    c = base_ctx();
    c.physical_non_vhid_event = 1;
    c.vhid_buttons_active = 1; c.vhid_mouse_dev_known = 1;
    ev = key_ev(GD_EVT_LEFT_DOWN, GD_TAP_HID);
    ev.f41 = 0; ev.f87 = 0x9999; ev.f45 = 1;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PHYSICAL_TAKEOVER &&
           r == GD_SHAPE_PHYSICAL_TAKEOVER);
    c = base_ctx();
    c.physical_non_vhid_event = 1;
    c.vhid_kbd_active = 1; c.vhid_kbd_dev_known = 1;
    ev = key_ev(GD_EVT_KEY_DOWN, GD_TAP_HID);
    ev.f41 = 0; ev.f87 = 0x9998; ev.f45 = 1; ev.keycode = 53;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PHYSICAL_TAKEOVER);
    ev.keycode = 0x00;
    assert(gd_classify_event(&ev, &c, &r) == GD_DECIDE_PASS_UNTOUCHED);
    puts("[PASS] f42 tunnel + physical takeover");
}
static void test_exit_and_compat(void) {
    gd_event_fields ev;
    gd_event_fields_init(&ev, GD_EVT_MOUSE_MOVED);
    ev.f41 = 77; ev.f42 = 0xABC; ev.f45 = 0; ev.f87 = 0; ev.f7 = 0;
    assert(!gd_exit_invariant_ok(&ev));
    assert(gd_exit_normalize(&ev, 0x1111, 0x2222) == 1);
    assert(ev.f41 == 0 && ev.f42 == 0 && ev.f45 == 1 && ev.f87 == 0x2222 && ev.f7 == 3);
    assert(gd_exit_invariant_ok(&ev));
    assert(gd_exit_normalize(&ev, 0x1111, 0x2222) == 0);

    gd_event_fields_init(&ev, GD_EVT_KEY_DOWN);
    ev.f41 = 5; ev.f42 = 9; ev.f45 = 3;
    gd_exit_normalize(&ev, 0x1111, 0x2222);
    assert(ev.f87 == 0x1111);

    assert(gd_is_exit_tap(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, 1, 1));
    assert(!gd_is_exit_tap(GD_EVT_KEY_DOWN, GD_TAP_SESSION, 1, 1));
    assert(gd_is_exit_tap(GD_EVT_SYSTEM_DEFINED, GD_TAP_SESSION, 1, 1));
    assert(!gd_is_exit_tap(GD_EVT_SYSTEM_DEFINED, GD_TAP_ANNOTATED, 1, 1));
    assert(gd_is_exit_tap(GD_EVT_KEY_DOWN, GD_TAP_SESSION, 0, 1));

    assert(gd_sysdef_excluded_from_annotated(14) == 1);
    assert(gd_sysdef_excluded_from_annotated(15) == 1);
    assert(gd_sysdef_excluded_from_annotated(26) == 1);
    assert(gd_sysdef_excluded_from_annotated(13) == 0);
    uint64_t base = GD_EVENT_MASK_BIT(GD_EVT_KEY_DOWN) | GD_EVENT_MASK_BIT(GD_EVT_SYSTEM_DEFINED);
    assert(gd_annotated_tap_mask(base, 1) == GD_EVENT_MASK_BIT(GD_EVT_KEY_DOWN));
    assert(gd_annotated_tap_mask(base, 0) == base);
    assert(gd_sysdef_normalize_deferred(1, GD_TAP_HID) == 1);
    assert(gd_sysdef_normalize_deferred(1, GD_TAP_SESSION) == 0);
    assert(gd_sysdef_exit_tap_id(1) == GD_TAP_SESSION);
    assert(gd_sysdef_exit_tap_id(0) == GD_TAP_ANNOTATED);
    assert(gd_sls_window_capture_options(14, 0) == 0x4);
    assert(gd_sls_window_capture_options(15, 0) == 0x5);
    assert(gd_sls_window_capture_options(26, 5) == 0x5);
    gd_macos_version v;
    assert(gd_parse_version("14.7.1", &v) == 0 && v.major == 14 && v.minor == 7 && v.patch == 1);
    assert(gd_parse_version("garbage", &v) != 0);

    gd_degraded_state dg;
    gd_degraded_init(&dg);
    assert(!gd_degraded_any(&dg));
    gd_degraded_inc(&dg, GD_DEGRADED_POSTTOPID_KEYBOARD);
    gd_degraded_add(&dg, GD_DEGRADED_SKYLIGHT_SCROLL, 2);
    assert(gd_degraded_any(&dg));
    assert(gd_degraded_count(&dg, GD_DEGRADED_POSTTOPID_KEYBOARD) == 1);
    assert(gd_degraded_count(&dg, GD_DEGRADED_SKYLIGHT_SCROLL) == 2);

    gd_ime_cache cache;
    gd_ime_cache_init(&cache);
    int is_ime = -1;
    assert(gd_ime_cache_put(&cache, 100, 111, 222, 1) == 0);
    assert(gd_ime_cache_get(&cache, 100, 111, 222, &is_ime) == 1 && is_ime == 1);
    assert(gd_ime_cache_get(&cache, 100, 111, 223, &is_ime) == 0);
    assert(gd_ime_cache_put(&cache, 100, 111, 222, 0) == 1);
    assert(gd_ime_cache_get(&cache, 100, 111, 222, &is_ime) == 1 && is_ime == 0);
    for (int i = 0; i < GD_IME_CACHE_CAP + 4; i++) {
        gd_ime_cache_put(&cache, 200 + i, 1, 2, 1);
    }
    assert(gd_ime_cache_put(&cache, 200, 1, 2, 1) == 0); // old entry evicted
    puts("[PASS] exit assertions, compat, degraded, IME cache");
}

int main(void) {
    test_ime_path();
    test_whitelist();
    test_shape_relay();
    test_shape_boundaries();
    test_shape_tunnel_takeover();
    test_exit_and_compat();
    puts("test_filter_classify: PASS");
    return 0;
}
