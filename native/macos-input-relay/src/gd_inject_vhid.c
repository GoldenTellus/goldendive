// SPDX-License-Identifier: MIT
// gd_inject_vhid.c — VHID bridge, SkyLight/SLPS injection paths for the probe.

#include "gd_inject_internal.h"
#include "gd_event.h"
#include "gd_hid_keymap.h"
#include "gd_lease.h"
#include "gd_relay_queue.h"
#include "gd_skylight.h"
#include "gd_vhid_client.h"

#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int open_bridge(const gd_inject_spec *s, gd_vhid_client *c,
                       gd_inject_result *r) {
    if (gd_vhid_client_open(c, s->manifest_path, s->override_endpoint_file,
                            s->override_token_file,
                            s->allow_same_uid_bridge) != 0) {
        gd_inj_set_unavailable(r, "bridge_unavailable");
        return -1;
    }
    return 0;
}

static int run_vhid_key(const gd_inject_spec *s, gd_inject_result *r) {
    uint8_t usage = gd_keycode_to_hid_usage(s->keycode);
    uint8_t mod_bit = gd_keycode_to_modifier_bit(s->keycode);
    if (usage == 0 && mod_bit == 0) {
        gd_inj_set_error(r, "error", "unmapped_keycode");
        return 0;
    }
    gd_vhid_client c;
    if (open_bridge(s, &c, r) != 0) return 0;
    uint8_t keys6[6] = {0};
    if (usage != 0) keys6[0] = usage;
    uint8_t mods = s->vhid_modifiers;
    if (mod_bit != 0) mods |= mod_bit;
    SDBridgeReply rep;
    int rc = gd_vhid_client_keyboard(&c, mods, keys6, &rep);
    int hold = s->hold_ms;
    if (hold < 20) hold = 20;
    if (hold > (int)GD_HOLD_MS_MAX) hold = (int)GD_HOLD_MS_MAX;
    usleep((useconds_t)hold * 1000u);
    uint8_t release_mods = (mod_bit != 0) ? (uint8_t)(mods & ~mod_bit) : mods;
    uint8_t empty[6] = {0};
    int rc2 = gd_vhid_client_keyboard(&c, release_mods, empty, &rep);
    r->bridge_reply = rep;
    r->has_bridge_reply = 1;
    gd_vhid_client_close(&c);
    if (rc != 0 || rc2 != 0) {
        gd_inj_set_error(r, "error", "bridge_request_failed");
        return 0;
    }
    r->ok = 1;
    r->available = 1;
    snprintf(r->status, sizeof(r->status), "ok");
    return 1;
}

static int run_vhid_point(const gd_inject_spec *s, gd_inject_result *r) {
    gd_vhid_client c;
    if (open_bridge(s, &c, r) != 0) return 0;
    SDBridgeReply rep;
    int rc = gd_vhid_client_pointing(&c, s->vhid_buttons,
                                     gd_clamp_int8((double)s->vhid_dx, 127),
                                     gd_clamp_int8((double)s->vhid_dy, 127),
                                     gd_clamp_int8((double)s->vhid_wheel_y, 20),
                                     gd_clamp_int8((double)s->vhid_wheel_x, 20),
                                     &rep);
    int rc2 = 0;
    if (rc == 0 && s->vhid_buttons != 0) {
        int hold = s->hold_ms;
        if (hold < 20) hold = 20;
        if (hold > (int)GD_HOLD_MS_MAX) hold = (int)GD_HOLD_MS_MAX;
        usleep((useconds_t)hold * 1000u);
        rc2 = gd_vhid_client_pointing(&c, 0, 0, 0, 0, 0, &rep);
    }
    r->bridge_reply = rep;
    r->has_bridge_reply = 1;
    gd_vhid_client_close(&c);
    if (rc != 0 || rc2 != 0) {
        gd_inj_set_error(r, "error", "bridge_request_failed");
        return 0;
    }
    r->ok = 1;
    r->available = 1;
    snprintf(r->status, sizeof(r->status), "ok");
    return 1;
}

static int run_skylight_key(const gd_inject_spec *s, gd_inject_result *r) {
    if (!gd_skylight_available()) {
        gd_inj_set_unavailable(r, gd_skylight_status_text());
        return 0;
    }
    if (s->target_pid <= 0) {
        gd_inj_set_error(r, "error", "target_pid_required");
        return 0;
    }
    int auth = 0;
    CGEventRef dn = gd_inj_make_key(s, 1);
    int rc = gd_skylight_post_event(dn, s->target_pid, 1, &auth);
    if (dn) CFRelease(dn);
    usleep(15000);
    CGEventRef up = gd_inj_make_key(s, 0);
    int rc2 = gd_skylight_post_event(up, s->target_pid, 1, NULL);
    if (up) CFRelease(up);
    r->auth_attached = auth;
    if (rc != 0 || rc2 != 0) {
        gd_inj_set_unavailable(r, gd_skylight_status_text());
        return 0;
    }
    r->ok = 1;
    r->available = 1;
    snprintf(r->status, sizeof(r->status), "ok");
    return 1;
}

static int run_skylight_pointer(const gd_inject_spec *s, gd_inject_result *r,
                                int scroll) {
    if (!gd_skylight_available()) {
        gd_inj_set_unavailable(r, gd_skylight_status_text());
        return 0;
    }
    if (s->target_pid <= 0) {
        gd_inj_set_error(r, "error", "target_pid_required");
        return 0;
    }
    CGEventRef ev = scroll ? gd_inj_make_scroll(s)
                           : gd_inj_make_mouse(s, s->event_type ? s->event_type
                                                                : GD_EVT_MOUSE_MOVED);
    if (!ev) {
        gd_inj_set_error(r, "error", "event_create_failed");
        return 0;
    }
    if (s->has_point) gd_skylight_set_window_location(ev, CGPointMake(s->x, s->y));
    int rc = gd_skylight_post_event(ev, s->target_pid, 0, NULL);
    CFRelease(ev);
    if (rc != 0) {
        gd_inj_set_unavailable(r, gd_skylight_status_text());
        return 0;
    }
    r->ok = 1;
    r->available = 1;
    snprintf(r->status, sizeof(r->status), "ok");
    return 1;
}

int gd_inj_run_vhid(const gd_inject_spec *s, gd_inject_result *r) {
    if (s->path == GD_INJ_VHID_KEY) return run_vhid_key(s, r);
    return run_vhid_point(s, r);
}

int gd_inj_run_skylight(const gd_inject_spec *s, gd_inject_result *r) {
    switch (s->path) {
        case GD_INJ_SKYLIGHT_KEY: return run_skylight_key(s, r);
        case GD_INJ_SKYLIGHT_SCROLL: return run_skylight_pointer(s, r, 1);
        default: return run_skylight_pointer(s, r, 0);
    }
}

int gd_inj_run_slps(const gd_inject_spec *s, gd_inject_result *r) {
    gd_skylight_symbols syms;
    gd_skylight_init(&syms);
    if (!syms.post_record || !syms.window_owner || !syms.connection_psn) {
        gd_inj_set_unavailable(r, gd_skylight_status_text());
        return 0;
    }
    if (s->window_id == 0) {
        gd_inj_set_error(r, "error", "window_id_required");
        return 0;
    }
    int rc = s->slps_active
        ? gd_skylight_post_activation(s->target_pid, s->window_id, 1)
        : gd_skylight_make_key(s->target_pid, s->window_id);
    if (rc != 0) {
        snprintf(r->detail, sizeof(r->detail), "slps_status=%d", rc);
        gd_inj_set_error(r, "error", r->detail);
        return 0;
    }
    r->ok = 1;
    r->available = 1;
    snprintf(r->status, sizeof(r->status), "ok");
    return 1;
}
