// SPDX-License-Identifier: MIT
// probe_inject_cli.c — `macos-input-probe inject` CLI.

#include "probe_common.h"
#include "gd_event.h"
#include "gd_inject.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int parse_path(const char *s, gd_inject_path *out) {
    if (!s) return -1;
    if (strcmp(s, "cgevent.hid") == 0) *out = GD_INJ_HID;
    else if (strcmp(s, "cgevent.session") == 0) *out = GD_INJ_SESSION;
    else if (strcmp(s, "cgevent.annotated") == 0) *out = GD_INJ_ANNOTATED;
    else if (strcmp(s, "cgevent.postToPid") == 0 || strcmp(s, "postpid") == 0) *out = GD_INJ_POSTPID;
    else if (strcmp(s, "vhid.keyboard") == 0) *out = GD_INJ_VHID_KEY;
    else if (strcmp(s, "vhid.pointing") == 0) *out = GD_INJ_VHID_POINT;
    else if (strcmp(s, "skylight.keyboard") == 0) *out = GD_INJ_SKYLIGHT_KEY;
    else if (strcmp(s, "skylight.mouse") == 0) *out = GD_INJ_SKYLIGHT_MOUSE;
    else if (strcmp(s, "skylight.scroll") == 0) *out = GD_INJ_SKYLIGHT_SCROLL;
    else if (strcmp(s, "slps.record") == 0) *out = GD_INJ_SLPS;
    else if (strcmp(s, "cgevent.systemDefined") == 0) *out = GD_INJ_SYSTEM_DEFINED;
    else if (strcmp(s, "ime.note") == 0) *out = GD_INJ_IME_NOTE;
    else return -1;
    return 0;
}

static int32_t parse_event_type(const char *s) {
    if (!s || !s[0]) return 0;
    if (strcmp(s, "keydown") == 0) return GD_EVT_KEY_DOWN;
    if (strcmp(s, "keyup") == 0) return GD_EVT_KEY_UP;
    if (strcmp(s, "flags") == 0) return GD_EVT_FLAGS_CHANGED;
    if (strcmp(s, "mousemove") == 0) return GD_EVT_MOUSE_MOVED;
    if (strcmp(s, "leftdown") == 0) return GD_EVT_LEFT_DOWN;
    if (strcmp(s, "leftup") == 0) return GD_EVT_LEFT_UP;
    if (strcmp(s, "rightdown") == 0) return GD_EVT_RIGHT_DOWN;
    if (strcmp(s, "rightup") == 0) return GD_EVT_RIGHT_UP;
    if (strcmp(s, "otherdown") == 0) return GD_EVT_OTHER_DOWN;
    if (strcmp(s, "otherup") == 0) return GD_EVT_OTHER_UP;
    if (strcmp(s, "leftdrag") == 0) return GD_EVT_LEFT_DRAGGED;
    if (strcmp(s, "scroll") == 0) return GD_EVT_SCROLL_WHEEL;
    if (strcmp(s, "sysdef") == 0) return GD_EVT_SYSTEM_DEFINED;
    return (int32_t)strtoll(s, NULL, 0);
}

static int parse_source(const char *s) {
    if (!s) return GD_SRC_NULL;
    if (strcmp(s, "hid") == 0) return GD_SRC_HID;
    if (strcmp(s, "combined") == 0) return GD_SRC_COMBINED;
    if (strcmp(s, "private") == 0) return GD_SRC_PRIVATE;
    return GD_SRC_NULL;
}

static void build_spec(int argc, char **argv, gd_inject_spec *s) {
    gd_inject_spec_init(s);
    gd_inject_path p = GD_INJ_HID;
    if (parse_path(probe_arg(argc, argv, "--path"), &p) == 0) s->path = p;
    s->target_pid = (pid_t)probe_arg_ll(argc, argv, "--target-pid", 0);
    s->event_type = parse_event_type(probe_arg(argc, argv, "--type"));
    s->keycode = (uint16_t)probe_arg_ll(argc, argv, "--keycode", 0);
    s->cg_flags = (CGEventFlags)probe_arg_ll(argc, argv, "--flags", 0);
    s->mouse_button = (int)probe_arg_ll(argc, argv, "--button", 0);
    s->x = (double)probe_arg_ll(argc, argv, "--x", 0);
    s->y = (double)probe_arg_ll(argc, argv, "--y", 0);
    s->has_point = probe_flag(argc, argv, "--x") || probe_flag(argc, argv, "--y");
    s->scroll_dy = (int)probe_arg_ll(argc, argv, "--scroll-dy", 0);
    s->scroll_dx = (int)probe_arg_ll(argc, argv, "--scroll-dx", 0);
    s->scroll_pixel = probe_flag(argc, argv, "--pixel") ? 1 : 0;
    s->click_count = (int)probe_arg_ll(argc, argv, "--click-count", 0);
    s->hold_ms = (int)probe_arg_ll(argc, argv, "--hold-ms", 0);
    s->key_down_only = probe_flag(argc, argv, "--key-down-only") ? 1 : 0;
    s->key_up_only = probe_flag(argc, argv, "--key-up-only") ? 1 : 0;
    s->source_kind = parse_source(probe_arg(argc, argv, "--source"));
    s->post_location = (int)probe_arg_ll(argc, argv, "--post-location", 0);
    s->window_id = (uint32_t)probe_arg_ll(argc, argv, "--window-id", 0);
    s->slps_active = probe_flag(argc, argv, "--slps-active") ? 1 : 0;

    s->vhid_modifiers = (uint8_t)probe_arg_ll(argc, argv, "--modifiers", 0);
    s->vhid_buttons = (uint32_t)probe_arg_ll(argc, argv, "--buttons", 0);
    s->vhid_dx = (int)probe_arg_ll(argc, argv, "--dx", 0);
    s->vhid_dy = (int)probe_arg_ll(argc, argv, "--dy", 0);
    s->vhid_wheel_y = (int)probe_arg_ll(argc, argv, "--wheel-y", 0);
    s->vhid_wheel_x = (int)probe_arg_ll(argc, argv, "--wheel-x", 0);

    const char *fields[] = {
        "--f40", "--f41", "--f42", "--f45", "--f51", "--f87", "--f91", "--f92", "--f101"
    };
    for (size_t i = 0; i < sizeof(fields) / sizeof(fields[0]); i++) {
        if (probe_flag(argc, argv, fields[i])) s->apply_fields = 1;
    }
    if (s->apply_fields) {
        s->set_f40 = probe_arg_ll(argc, argv, "--f40", 0);
        s->set_f41 = probe_arg_ll(argc, argv, "--f41", 0);
        s->set_f42 = probe_arg_ll(argc, argv, "--f42", 0);
        s->set_f45 = probe_arg_ll(argc, argv, "--f45", 1);
        s->set_f51 = probe_arg_ll(argc, argv, "--f51", 0);
        s->set_f87 = probe_arg_ll(argc, argv, "--f87", 0);
        s->set_f91 = probe_arg_ll(argc, argv, "--f91", 0);
        s->set_f92 = probe_arg_ll(argc, argv, "--f92", 0);
        if (probe_flag(argc, argv, "--f101")) {
            s->set_f101 = probe_arg_ll(argc, argv, "--f101", 0);
            s->apply_f101 = 1;
        }
    }
    s->manifest_path = probe_arg(argc, argv, "--manifest");
    s->override_endpoint_file = probe_arg(argc, argv, "--endpoint-file");
    s->override_token_file = probe_arg(argc, argv, "--token-file");
    s->allow_same_uid_bridge = probe_flag(argc, argv, "--allow-same-uid") ? 1 : 0;
}

int probe_cmd_inject(int argc, char **argv) {
    int as_json = probe_flag(argc, argv, "--json");
    gd_inject_spec spec;
    build_spec(argc, argv, &spec);
    gd_inject_result res;
    gd_inject_result_init(&res);
    gd_inject_once(&spec, &res);
    if (as_json) {
        fputs("{\"ok\":", stdout);
        probe_json_bool(stdout, res.ok);
        fputs(",\"path\":", stdout);
        probe_json_string(stdout, gd_inject_path_name(spec.path));
        fputs(",\"status\":", stdout);
        probe_json_string(stdout, res.status);
        fputs(",\"available\":", stdout);
        probe_json_bool(stdout, res.available);
        fputs(",\"auth_attached\":", stdout);
        probe_json_bool(stdout, res.auth_attached);
        fputs(",\"detail\":", stdout);
        probe_json_string(stdout, res.detail);
        if (res.has_bridge_reply) {
            SDBridgeReply *b = &res.bridge_reply;
            fprintf(stdout, ",\"bridge\":{\"ok\":%d,\"connected\":%d,\"kbd_ready\":%d,"
                    "\"pointing_ready\":%d,\"reports_sent\":%llu,\"reports_failed\":%llu}",
                    b->ok, b->connected, b->kbd_ready, b->pointing_ready,
                    (unsigned long long)b->reports_sent,
                    (unsigned long long)b->reports_failed);
        }
        fputs("}\n", stdout);
    } else {
        printf("inject path=%s status=%s available=%d detail=%s\n",
               gd_inject_path_name(spec.path), res.status, res.available, res.detail);
    }
    return res.ok ? 0 : 2;
}
