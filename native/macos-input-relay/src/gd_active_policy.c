// SPDX-License-Identifier: MIT
// gd_active_policy.c — Event conversion, passthrough normalization and
// per-decision counter bookkeeping for the active engine.

#include "gd_active_internal.h"
#include "gd_compat.h"

#include <string.h>

gd_event_fields gd_active_fields_from_event(const gd_active_event *ev) {
    gd_event_fields f;
    gd_event_fields_init(&f, ev->type);
    f.tap_id = ev->tap_id;
    f.f7 = ev->f7;
    f.f40 = ev->f40;
    f.f41 = ev->f41;
    f.f42 = ev->f42;
    f.f45 = ev->f45;
    f.f51 = ev->f51;
    f.f87 = ev->f87;
    f.f91 = ev->f91;
    f.f92 = ev->f92;
    f.f101 = ev->f101;
    f.keycode = ev->keycode;
    f.is_pure_unicode = (uint8_t)(ev->is_pure_unicode ? 1 : 0);
    f.is_ime_sender = (uint8_t)(ev->is_ime_sender ? 1 : 0);
    return f;
}

static int64_t exit_dev(const gd_active_engine *e, const gd_active_event *ev,
                        int keyboard) {
    if (ev->f87 != 0) return ev->f87;
    return keyboard ? gd_dev_learn_kbd_id(&e->dev)
                    : gd_dev_learn_mouse_id(&e->dev);
}

int gd_active_apply_passthrough(gd_active_engine *e, const gd_active_event *ev,
                                uint64_t now, gd_active_result *r) {
    int32_t type = ev->type;
    int exit_tap = gd_is_exit_tap(type, ev->tap_id, e->cfg.has_annotated_tap,
                                  gd_sysdef_excluded_from_annotated(
                                      e->cfg.macos_major));
    int changed = 0;
    if (r->decision == GD_DECIDE_DEFER) return 0;
    if (r->decision == GD_DECIDE_TUNNEL_KEEP) {
        int kbd = gd_event_is_keyboard(type);
        int is_vhid = kbd ? gd_dev_learn_is_vhid_kbd(&e->dev, ev->f87)
                          : gd_dev_learn_is_vhid_mouse(&e->dev, ev->f87);
        if (gd_f42_should_stamp(&e->f42, now, r->out_fields.f42, is_vhid,
                                ev->tap_id)) {
            gd_f42_apply_fields(&r->out_fields.f101, &r->out_fields.f42,
                                gd_f42_carry(&e->f42));
            changed = 1;
            e->counters.f42_stamps++;
        }
        if (r->out_fields.f45 != 1) {
            r->out_fields.f45 = 1;
            changed = 1;
        }
        if (gd_f42_active(&e->f42, now) && r->out_fields.f42 != 0) {
            gd_f42_refresh(&e->f42, now);
        }
        return changed;
    }
    if (r->decision == GD_DECIDE_TUNNEL_STRIP) {
        int64_t old_f101 = r->out_fields.f101;
        int64_t old_f42 = r->out_fields.f42;
        gd_f42_apply_fields(&r->out_fields.f101, &r->out_fields.f42, 0);
        if (old_f42 != 0 || (old_f101 & 0x02)) {
            changed = 1;
            e->counters.f42_strips++;
        }
    }
    if (exit_tap) {
        int64_t lk = exit_dev(e, ev, 1);
        int64_t lm = exit_dev(e, ev, 0);
        if (gd_exit_normalize(&r->out_fields, lk, lm)) changed = 1;
    }
    return changed;
}

void gd_active_register_reason_counter(gd_active_engine *e,
                                       gd_shape_reason reason) {
    switch (reason) {
        case GD_SHAPE_NON_WHITELISTED_SENDER:
        case GD_SHAPE_PRE_SPOOFED_NO_SENDER:
            e->counters.sender_rejections++;
            break;
        case GD_SHAPE_DIRECTED_F40_KEYBOARD:
        case GD_SHAPE_DIRECTED_F40_BACKGROUND_MOUSE:
        case GD_SHAPE_DIRECTED_F51:
        case GD_SHAPE_DIRECTED_F91:
        case GD_SHAPE_DIRECTED_F92:
        case GD_SHAPE_SAME_WINDOW_UNCONFIRMED:
        case GD_SHAPE_UNICODE:
        case GD_SHAPE_UNMAPPED_KEY:
        case GD_SHAPE_UNSUPPORTED_TYPE:
            e->counters.shape_rejections++;
            break;
        case GD_SHAPE_IME:
            e->counters.ime_bypass++;
            break;
        case GD_SHAPE_SYSTEM_DEFINED:
            e->counters.sysdef_passthrough++;
            break;
        case GD_SHAPE_HELPER_NOOP:
            e->counters.helper_noop++;
            break;
        default:
            break;
    }
}

void gd_active_finish_result(gd_active_engine *e, gd_active_result *r,
                             gd_active_result *out) {
    if (!e || !r) return;
    if (r->consumed) e->counters.consumed++;
    else e->counters.passed++;
    if (out) *out = *r;
}
