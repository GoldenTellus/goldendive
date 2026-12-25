// SPDX-License-Identifier: MIT
// probe_matrix_security.c — T6 identity whitelist, T7 watchdog/takeover and T8
// policy rows for the T1–T8 visibility matrix.

#include "probe_matrix.h"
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

static void build_t6_identity(matrix_ctx *ctx) {
    gd_sender_identity self;
    if (gd_sender_identity_self(&self) != 0 || self.identifier[0] == '\0') {
        matrix_row *r = matrix_add_row(ctx, "T6.whitelist_self",
                                       "self_secode_whitelist", "identity.self");
        row_set_status(r, "skipped");
        row_note(r, "self identity has no SecCode identifier (unsigned probe)");
    } else {
        gd_sender_whitelist wl;
        gd_whitelist_init(&wl, 0);
        gd_sender_identity entry = self;
        entry.identity_flags |= GD_SENDER_REQUIRE_VALID_SIGNATURE;
        gd_sender_identity reuse = self;
        reuse.start_sec += 1;
        gd_sender_identity other_pid = self;
        other_pid.pid += 1;
        gd_sender_identity wrong_id = self;
        snprintf(wrong_id.identifier, sizeof(wrong_id.identifier), "%s.other", self.identifier);
        gd_sender_identity team_entry = self;
        team_entry.team_id[0] = 'T';
        team_entry.team_id[1] = '\0';
        team_entry.identity_flags |= GD_SENDER_REQUIRE_TEAM_ID;
        int ok = gd_whitelist_add(&wl, &entry) == 0 &&
                 gd_whitelist_matches(&wl, &self) == 1 &&
                 gd_whitelist_matches(&wl, &reuse) == 0 &&
                 gd_whitelist_matches(&wl, &other_pid) == 0 &&
                 gd_whitelist_matches(&wl, &wrong_id) == 0;
        gd_sender_whitelist wl2;
        gd_whitelist_init(&wl2, 0);
        int team_added = gd_whitelist_add(&wl2, &team_entry);
        // Ad-hoc identity with a Team ID is rejected at add time (fail-closed);
        // if accepted, matching must still fail because the candidate has no Team ID.
        ok = ok && (team_added != 0 || gd_whitelist_matches(&wl2, &self) == 0);
        matrix_row *r = matrix_add_row(ctx, "T6.whitelist_self",
                                       "self_secode_whitelist", "identity.self");
        row_set_status(r, ok ? "pass" : "fail");
        row_note(r, "pid+start+SecCode identifier match; start/pid/id mismatches rejected");
        if (self.identity_flags & GD_IDENTITY_FLAG_ADHOC) {
            row_note(r, "probe is ad-hoc signed (no Team ID); Team-ID policy rejects it");
        }
    }

    gd_sender_whitelist wl;
    gd_whitelist_init(&wl, 0);
    gd_sender_identity a;
    memset(&a, 0, sizeof(a));
    a.pid = 500; a.start_sec = 1000; a.start_usec = 5;
    snprintf(a.identifier, sizeof(a.identifier), "com.example.sender");
    snprintf(a.team_id, sizeof(a.team_id), "TEAM123");
    a.identity_flags = GD_IDENTITY_FLAG_VALID_SIGNATURE |
                       GD_SENDER_REQUIRE_VALID_SIGNATURE |
                       GD_SENDER_REQUIRE_TEAM_ID;
    gd_sender_identity b = a;
    b.start_sec += 1;
    gd_sender_identity c = a;
    c.team_id[0] = '\0';
    gd_sender_identity d = a;
    d.identity_flags &= ~GD_SENDER_REQUIRE_TEAM_ID;
    d.identity_flags &= ~GD_SENDER_REQUIRE_VALID_SIGNATURE;
    int ok = gd_whitelist_add(&wl, &a) == 0 &&
             gd_whitelist_matches(&wl, &d) == 1 &&
             gd_whitelist_matches(&wl, &b) == 0 &&
             gd_whitelist_matches(&wl, &c) == 0;
    matrix_row *r = matrix_add_row(ctx, "T6.pid_reuse", "pid_reuse_team_signature",
                                   "identity.policy");
    row_set_status(r, ok ? "pass" : "fail");
    row_note(r, "pid+start+Team ID policy rejects PID reuse and missing Team ID");
}

static void build_t7_pure(matrix_ctx *ctx) {
    gd_event_fields ev;
    gd_classify_ctx c = base_ctx();
    c.physical_non_vhid_event = 1;
    c.vhid_kbd_active = 1; c.vhid_kbd_dev_known = 1;
    gd_event_fields_init(&ev, GD_EVT_KEY_DOWN);
    ev.tap_id = GD_TAP_HID; ev.f41 = 0; ev.f87 = 0x9999; ev.f45 = 1;
    ev.keycode = 53;
    add_classified(ctx, "T7.physical_esc", "physical_esc_takeover",
                   "physical.key", &ev, &c,
                   GD_DECIDE_PHYSICAL_TAKEOVER, GD_SHAPE_PHYSICAL_TAKEOVER);
    c = base_ctx();
    c.physical_non_vhid_event = 1;
    c.vhid_buttons_active = 1; c.vhid_mouse_dev_known = 1;
    gd_event_fields_init(&ev, GD_EVT_LEFT_DOWN);
    ev.tap_id = GD_TAP_HID; ev.f41 = 0; ev.f87 = 0x9998; ev.f45 = 1;
    add_classified(ctx, "T7.physical_mouse", "physical_mouse_takeover",
                   "physical.mouse", &ev, &c,
                   GD_DECIDE_PHYSICAL_TAKEOVER, GD_SHAPE_PHYSICAL_TAKEOVER);
    c = base_ctx();
    c.backend_ready = 0;
    gd_event_fields_init(&ev, GD_EVT_KEY_DOWN);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 4242; ev.keycode = 0x00;
    add_classified(ctx, "T7.offline_failopen", "offline_fail_open",
                   "cgevent.hid", &ev, &c,
                   GD_DECIDE_OFFLINE_FAILOPEN, GD_SHAPE_OFFLINE);

    gd_watchdog w;
    gd_watchdog_init(&w);
    gd_watchdog_set_held_mouse(&w, GD_HID_BTN_LEFT, 0);
    gd_watchdog_action act;
    gd_watchdog_tick(&w, GD_MOUSE_WATCHDOG_USEC - 1, &act);
    int mouse_ok = !act.release_mouse;
    gd_watchdog_tick(&w, GD_MOUSE_WATCHDOG_USEC, &act);
    mouse_ok = mouse_ok && act.release_mouse && w.buttons_mask == 0;
    matrix_row *rm = matrix_add_row(ctx, "T7.watchdog_mouse",
                                    "mouse_watchdog_1_5s", "watchdog.mouse");
    row_set_status(rm, mouse_ok ? "pass" : "fail");

    gd_watchdog_init(&w);
    gd_watchdog_set_held_keyboard(&w, 1, 0);
    gd_watchdog_tick(&w, GD_KEYBOARD_WATCHDOG_USEC - 1, &act);
    int kbd_ok = !act.release_keyboard;
    gd_watchdog_tick(&w, GD_KEYBOARD_WATCHDOG_USEC, &act);
    kbd_ok = kbd_ok && act.release_keyboard && !w.kbd_held;
    matrix_row *rk = matrix_add_row(ctx, "T7.watchdog_keyboard",
                                    "keyboard_watchdog_3s", "watchdog.keyboard");
    row_set_status(rk, kbd_ok ? "pass" : "fail");

    gd_watchdog_init(&w);
    gd_watchdog_set_held_mouse(&w, GD_HID_BTN_LEFT, 0);
    gd_lease_begin(&w, GD_LEASE_MOUSE, 5000, 0);
    gd_watchdog_tick(&w, 2000000, &act);
    int lease_ok = !act.release_mouse;
    gd_watchdog_tick(&w, 4999999, &act);
    lease_ok = lease_ok && !act.release_mouse;
    gd_watchdog_tick(&w, 5000000, &act);
    lease_ok = lease_ok && act.release_mouse;
    matrix_row *rl = matrix_add_row(ctx, "T7.hold_lease_5000",
                                    "hold_ms_lease_covers_5s", "lease.mouse");
    row_set_status(rl, lease_ok ? "pass" : "fail");
    row_note(rl, "explicit lease renews coverage to hold_ms max 5000ms");

    gd_watchdog_init(&w);
    gd_watchdog_set_held_mouse(&w, GD_HID_BTN_LEFT, 0);
    gd_lease_begin(&w, GD_LEASE_MOUSE, 2000, 0);
    gd_lease_renew(&w, GD_LEASE_MOUSE, 5000, 1000000);
    int cap_ok = gd_lease_expire(&w) == 5000000 &&
                 gd_lease_renew(&w, GD_LEASE_MOUSE, 5000, 6000000) == 5000000;
    gd_watchdog_tick(&w, 4999999, &act);
    cap_ok = cap_ok && !act.release_mouse;
    gd_watchdog_tick(&w, 5000000, &act);
    cap_ok = cap_ok && act.release_mouse;
    matrix_row *rc = matrix_add_row(ctx, "T7.lease_renew_cap",
                                    "lease_renewal_hard_cap", "lease.renew");
    row_set_status(rc, cap_ok ? "pass" : "fail");

    gd_failsafe_action fa = gd_offline_failsafe(0, 1, 1);
    int fs_ok = fa.should_reset == 1 && fa.should_pass_through == 1 &&
                gd_offline_failsafe(1, 1, 1).should_reset == 0 &&
                gd_physical_takeover_needed(1, 1, 1, GD_EVT_KEY_DOWN, 53) == 1 &&
                gd_physical_takeover_needed(1, 1, 1, GD_EVT_KEY_DOWN, 0) == 0;
    matrix_row *rf = matrix_add_row(ctx, "T7.failsafe_helpers",
                                    "offline_and_takeover_helpers", "failsafe");
    row_set_status(rf, fs_ok ? "pass" : "fail");
}

static void build_t8(matrix_ctx *ctx) {
    gd_event_fields ev;
    gd_classify_ctx c = base_ctx();
    c.backend_ready = 0;
    gd_event_fields_init(&ev, GD_EVT_KEY_DOWN);
    ev.tap_id = GD_TAP_ANNOTATED; ev.f41 = 4242; ev.keycode = 0x00;
    add_classified(ctx, "T8.offline_failopen", "offline_fail_open", "cgevent.hid",
                   &ev, &c, GD_DECIDE_OFFLINE_FAILOPEN, GD_SHAPE_OFFLINE);

    gd_tap_retry_state rt;
    gd_tap_retry_init(&rt);
    int retry_ok = gd_tap_retry_due(&rt, 0) == 1;
    gd_tap_retry_failed(&rt, 1000);
    retry_ok = retry_ok && gd_tap_retry_due(&rt, 1000) == 0 &&
               gd_tap_retry_due(&rt, 1001000) == 1;
    gd_tap_retry_succeeded(&rt);
    retry_ok = retry_ok && gd_tap_retry_due(&rt, 1001000) == 1 &&
               rt.consecutive_failures == 0;
    matrix_row *rr = matrix_add_row(ctx, "T8.tap_retry",
                                    "tap_incomplete_retry_1s", "tap.retry");
    row_set_status(rr, retry_ok ? "pass" : "fail");

    int five_ok = gd_tap_five_set_complete(GD_TAP_BIT_ALL) == 1 &&
                  gd_tap_five_set_complete(GD_TAP_BIT_ALL & ~GD_TAP_BIT_ANNOTATED) == 0 &&
                  gd_tap_health_interval_ms(1, 1) == 5000 &&
                  gd_tap_health_interval_ms(1, 0) == 1000 &&
                  gd_tap_disabled_requires_rebuild(1) == 0 &&
                  gd_tap_disabled_requires_rebuild(0) == 1;
    matrix_row *rf = matrix_add_row(ctx, "T8.tap_set_policy",
                                    "five_tap_set_health_rebuild", "tap.policy");
    row_set_status(rf, five_ok ? "pass" : "fail");

    matrix_row *rm = matrix_add_row(ctx, "T8.disabled_revoked_uninstall",
                                    "disable_mode_revoke_tcc_uninstall",
                                    "owner.manual");
    row_set_status(rm, "manual_required");
    row_note(rm, "owner-only drill: disable anti-detect mode, revoke TCC, uninstall driver/bridge");
    row_note(rm, "probe is read-only and never modifies TCC/driver/daemons/system settings");
}


void matrix_build_security(matrix_ctx *ctx) {
    build_t6_identity(ctx);
    build_t7_pure(ctx);
    build_t8(ctx);
}
