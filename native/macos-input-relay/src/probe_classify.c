// SPDX-License-Identifier: MIT
// probe_classify.c — `macos-input-probe classify` offline classifier CLI.

#include "probe_common.h"
#include "gd_input_filter.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int32_t parse_type(const char *s) {
    if (!s || !s[0]) return 0;
    if (strcmp(s, "keydown") == 0) return GD_EVT_KEY_DOWN;
    if (strcmp(s, "keyup") == 0) return GD_EVT_KEY_UP;
    if (strcmp(s, "flags") == 0) return GD_EVT_FLAGS_CHANGED;
    if (strcmp(s, "mousemove") == 0) return GD_EVT_MOUSE_MOVED;
    if (strcmp(s, "leftdown") == 0) return GD_EVT_LEFT_DOWN;
    if (strcmp(s, "leftup") == 0) return GD_EVT_LEFT_UP;
    if (strcmp(s, "scroll") == 0) return GD_EVT_SCROLL_WHEEL;
    if (strcmp(s, "sysdef") == 0) return GD_EVT_SYSTEM_DEFINED;
    return (int32_t)strtoll(s, NULL, 0);
}

static void build_inputs(int argc, char **argv, gd_event_fields *ev,
                         gd_classify_ctx *ctx) {
    gd_event_fields_init(ev, parse_type(probe_arg(argc, argv, "--type")));
    gd_classify_ctx_init(ctx);
    ev->tap_id = (int32_t)probe_arg_ll(argc, argv, "--tap-id", GD_TAP_ANNOTATED);
    ev->f7 = probe_arg_ll(argc, argv, "--f7", 0);
    ev->f40 = probe_arg_ll(argc, argv, "--f40", 0);
    ev->f41 = probe_arg_ll(argc, argv, "--f41", 0);
    ev->f42 = probe_arg_ll(argc, argv, "--f42", 0);
    ev->f45 = probe_arg_ll(argc, argv, "--f45", 1);
    ev->f51 = probe_arg_ll(argc, argv, "--f51", 0);
    ev->f87 = probe_arg_ll(argc, argv, "--f87", 0);
    ev->f91 = probe_arg_ll(argc, argv, "--f91", 0);
    ev->f92 = probe_arg_ll(argc, argv, "--f92", 0);
    ev->f101 = probe_arg_ll(argc, argv, "--f101", 0);
    ev->keycode = (uint16_t)probe_arg_ll(argc, argv, "--keycode", 0);
    ev->is_pure_unicode = probe_flag(argc, argv, "--pure-unicode") ? 1 : 0;
    ev->is_ime_sender = probe_flag(argc, argv, "--ime") ? 1 : 0;

    ctx->backend_ready = probe_flag(argc, argv, "--offline") ? 0 : 1;
    ctx->vhid_buttons_active = (int)probe_arg_ll(argc, argv, "--vhid-buttons", 0);
    ctx->vhid_kbd_active = (int)probe_arg_ll(argc, argv, "--vhid-kbd", 0);
    ctx->vhid_mouse_dev_known = (int)probe_arg_ll(argc, argv, "--vhid-mouse-dev-known", 1);
    ctx->vhid_kbd_dev_known = (int)probe_arg_ll(argc, argv, "--vhid-kbd-dev-known", 1);
    ctx->is_vhid_mouse_dev = (int)probe_arg_ll(argc, argv, "--is-vhid-mouse", 0);
    ctx->is_vhid_kbd_dev = (int)probe_arg_ll(argc, argv, "--is-vhid-kbd", 0);
    ctx->physical_non_vhid_event = (int)probe_arg_ll(argc, argv, "--physical-non-vhid", 0);
    ctx->foreground_pid = (int)probe_arg_ll(argc, argv, "--foreground-pid", 0);
    ctx->frontmost_window_id = (int)probe_arg_ll(argc, argv, "--frontmost-window", 0);
    ctx->same_window_confirmed = probe_flag(argc, argv, "--same-window") ? 1 : 0;
    if (probe_flag(argc, argv, "--no-annotated")) ctx->has_annotated_tap = 0;
    if (probe_flag(argc, argv, "--no-sysdef-exclude")) ctx->macos_excludes_sysdef_annotated = 0;
    if (probe_flag(argc, argv, "--retired-gen")) ctx->tap_generation_current = 0;
    ctx->whitelist_sender_ok = probe_flag(argc, argv, "--whitelist-ok") ? 1 : 0;
    ctx->carry_f42 = probe_arg_ll(argc, argv, "--carry-f42", 0);
    ctx->carry_f42_active = probe_flag(argc, argv, "--carry-active") ? 1 : 0;
    if (probe_flag(argc, argv, "--noop-flags")) ctx->noop_flags_changed = 1;
    if (probe_flag(argc, argv, "--zero-scroll")) ctx->zero_delta_scroll = 1;
}

int probe_cmd_classify(int argc, char **argv) {
    int as_json = probe_flag(argc, argv, "--json");
    gd_event_fields ev;
    gd_classify_ctx ctx;
    build_inputs(argc, argv, &ev, &ctx);
    gd_shape_reason reason = GD_SHAPE_OK;
    gd_decision d = gd_classify_event(&ev, &ctx, &reason);
    gd_event_fields norm = ev;
    int changed = gd_exit_normalize(&norm, 0x1111, 0x2222);
    int exit_ok = gd_exit_invariant_ok(&norm);

    if (as_json) {
        fputs("{\"ok\":true,\"decision\":", stdout);
        probe_json_string(stdout, gd_decision_name(d));
        fputs(",\"reason\":", stdout);
        probe_json_string(stdout, gd_shape_reason_name(reason));
        fputs(",\"exit_invariant_after_normalize\":", stdout);
        probe_json_bool(stdout, exit_ok);
        fprintf(stdout, ",\"normalize_changed\":%d", changed);
        fprintf(stdout, ",\"input\":{\"type\":%d,\"type_name\":", ev.type);
        probe_json_string(stdout, gd_event_type_name(ev.type));
        fprintf(stdout, ",\"tap_id\":%d,\"f40\":%lld,\"f41\":%lld,\"f42\":%lld,\"f45\":%lld,\"f51\":%lld,\"f87\":%lld,\"f91\":%lld,\"f92\":%lld,\"keycode\":%u}",
                ev.tap_id, (long long)ev.f40, (long long)ev.f41, (long long)ev.f42,
                (long long)ev.f45, (long long)ev.f51, (long long)ev.f87,
                (long long)ev.f91, (long long)ev.f92, (unsigned)ev.keycode);
        fputs("}\n", stdout);
    } else {
        printf("decision=%s reason=%s exit_invariant=%d\n",
               gd_decision_name(d), gd_shape_reason_name(reason), exit_ok);
    }
    return 0;
}
