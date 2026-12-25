// SPDX-License-Identifier: MIT
// gd_active.c — Active relay engine: config, state setters, event processing.

#include "gd_active_internal.h"
#include "gd_compat.h"

#include <string.h>

void gd_active_config_init(gd_active_config *cfg) {
    if (!cfg) return;
    memset(cfg, 0, sizeof(*cfg));
    cfg->macos_major = 14;
    cfg->has_annotated_tap = 1;
    cfg->screen_recording_ready = 1;
    cfg->accessibility_ready = 1;
    cfg->f42_token = GD_F42_TOKEN_DEFAULT;
    cfg->converge_sync = 0;
    cfg->warp_fallback = 1;
    cfg->warp_threshold_px = GD_CURSOR_WARP_FALLBACK_PX;
}

void gd_active_engine_init(gd_active_engine *e, const gd_active_config *cfg) {
    if (!e) return;
    memset(e, 0, sizeof(*e));
    if (cfg) e->cfg = *cfg;
    else gd_active_config_init(&e->cfg);
    if (e->cfg.f42_token == 0) e->cfg.f42_token = GD_F42_TOKEN_DEFAULT;
    if (e->cfg.warp_threshold_px <= 0) {
        e->cfg.warp_threshold_px = GD_CURSOR_WARP_FALLBACK_PX;
    }
    gd_whitelist_init(&e->whitelist, 0);
    gd_relay_queue_init(&e->queue);
    gd_f42_init(&e->f42);
    gd_watchdog_init(&e->watchdog);
    gd_force_lock_init(&e->force_lock);
    gd_dev_learn_init(&e->dev);
    gd_cursor_init(&e->cursor);
    gd_safety_policy_init(&e->safety);
    gd_degraded_init(&e->degraded);
    e->generation = 1;
    e->backend_ready = 0;
}

int gd_active_add_sender(gd_active_engine *e, const gd_sender_identity *id) {
    if (!e) return -1;
    return gd_whitelist_add(&e->whitelist, id);
}

void gd_active_set_safety_policy(gd_active_engine *e,
                                 const gd_safety_policy *p) {
    if (!e || !p) return;
    e->safety = *p;
}

void gd_active_set_safety_query(gd_active_engine *e,
                                int (*query)(void *user, gd_safety_input *out),
                                void *user) {
    if (!e) return;
    e->safety.query = query;
    e->safety.user = user;
}

void gd_active_set_backend_ready(gd_active_engine *e, int ready) {
    if (!e) return;
    int was = e->backend_ready;
    e->backend_ready = ready ? 1 : 0;
    if (was && !e->backend_ready) {
        gd_degraded_inc(&e->degraded, GD_DEGRADED_BACKEND_OFFLINE);
    }
}

void gd_active_set_window_context(gd_active_engine *e, int foreground_pid,
                                  int frontmost_window_id) {
    if (!e) return;
    e->foreground_pid = foreground_pid;
    e->frontmost_window_id = frontmost_window_id;
}

void gd_active_set_cursor(gd_active_engine *e, double x, double y, int known) {
    if (!e) return;
    e->cursor_x = x;
    e->cursor_y = y;
    e->cursor_known = known ? 1 : 0;
    e->cursor_pending = 0;
    gd_cursor_cancel(&e->cursor);
}

void gd_active_set_prereqs(gd_active_engine *e, int screen_recording_ready,
                           int accessibility_ready) {
    if (!e) return;
    e->cfg.screen_recording_ready = screen_recording_ready ? 1 : 0;
    e->cfg.accessibility_ready = accessibility_ready ? 1 : 0;
}

void gd_active_set_generation(gd_active_engine *e, uint64_t generation) {
    if (!e) return;
    e->generation = generation ? generation : 1;
}

int gd_active_prereqs_ready(const gd_active_engine *e) {
    if (!e) return 0;
    return e->cfg.screen_recording_ready && e->cfg.accessibility_ready;
}

void gd_active_sync_counters(gd_active_engine *e) {
    if (!e) return;
    e->counters.moves_coalesced = e->queue.coalesced;
    e->counters.evicted_moves = e->queue.evicted_moves;
    e->counters.dropped_moves = e->queue.dropped_moves;
    e->counters.resets_overflow = e->queue.overflow_resets;
}

gd_shape_reason gd_active_safety_reason(gd_safety_verdict v) {
    switch (v) {
        case GD_SAFETY_ALLOW: return GD_SHAPE_OK;
        case GD_SAFETY_DENY_PASSWORD: return GD_SHAPE_SAFETY_PASSWORD;
        case GD_SAFETY_DENY_SECURE_FIELD: return GD_SHAPE_SAFETY_SECURE_FIELD;
        case GD_SAFETY_DENY_SECURE_INPUT: return GD_SHAPE_SAFETY_SECURE_INPUT;
        case GD_SAFETY_DENY_SCREEN_LOCKED:
            return GD_SHAPE_SAFETY_SCREEN_LOCKED;
        case GD_SAFETY_DENY_HIGH_RISK: return GD_SHAPE_SAFETY_HIGH_RISK;
        case GD_SAFETY_DENY_UNCONFIRMED: return GD_SHAPE_SAFETY_UNCONFIRMED;
        default: return GD_SHAPE_SAFETY_UNAVAILABLE;
    }
}

gd_decision gd_active_process(gd_active_engine *e, const gd_active_event *ev,
                              const gd_bridge_sink *sink,
                              gd_active_result *out) {
    gd_active_result r;
    memset(&r, 0, sizeof(r));
    r.decision = GD_DECIDE_PASS_UNTOUCHED;
    r.reason = GD_SHAPE_UNSUPPORTED_TYPE;
    r.safety = GD_SAFETY_ALLOW;
    if (out) *out = r;
    if (!e || !ev) return GD_DECIDE_PASS_UNTOUCHED;

    uint64_t now = ev->timestamp_usec ? ev->timestamp_usec : e->now_usec;
    e->now_usec = now;
    e->events_seq++;
    e->counters.events++;

    r.out_fields = gd_active_fields_from_event(ev);
    if (ev->generation != 0 && ev->generation != e->generation) {
        e->counters.tap_retired++;
        r.reason = GD_SHAPE_RETIRED_GENERATION;
        gd_active_finish_result(e, &r, out);
        return r.decision;
    }

    int kbd = gd_event_is_keyboard(ev->type);
    int is_vhid_kbd = gd_dev_learn_is_vhid_kbd(&e->dev, ev->f87);
    int is_vhid_mouse = gd_dev_learn_is_vhid_mouse(&e->dev, ev->f87);
    int vhid_any = is_vhid_kbd || is_vhid_mouse;
    int physical = ev->f41 == 0 && ev->f87 != 0 && ev->f42 == 0 &&
                   ev->f45 == 1 && !vhid_any;
    if (physical) gd_dev_learn_observe(&e->dev, kbd, ev->f87);

    gd_classify_ctx ctx;
    gd_classify_ctx_init(&ctx);
    ctx.backend_ready = e->backend_ready && gd_active_prereqs_ready(e);
    ctx.vhid_buttons_active = e->mouse_buttons != 0;
    ctx.vhid_kbd_active = e->kbd_held;
    ctx.vhid_mouse_dev_known = gd_dev_learn_mouse_known(&e->dev);
    ctx.vhid_kbd_dev_known = gd_dev_learn_kbd_known(&e->dev);
    ctx.is_vhid_mouse_dev = is_vhid_mouse;
    ctx.is_vhid_kbd_dev = is_vhid_kbd;
    ctx.physical_non_vhid_event = physical;
    ctx.foreground_pid = e->foreground_pid;
    ctx.frontmost_window_id = e->frontmost_window_id;
    ctx.same_window_confirmed = gd_same_window_confirm(
        (int)ev->f40, ev->f51, ev->f91, ev->f92, e->foreground_pid,
        e->frontmost_window_id);
    ctx.has_annotated_tap = e->cfg.has_annotated_tap;
    ctx.macos_excludes_sysdef_annotated =
        gd_sysdef_excluded_from_annotated(e->cfg.macos_major);
    ctx.tap_generation_current = 1;
    ctx.whitelist_sender_ok = ev->sender_resolved &&
                              gd_whitelist_matches(&e->whitelist, &ev->sender);
    ctx.carry_f42 = gd_f42_carry(&e->f42);
    ctx.carry_f42_active = gd_f42_active(&e->f42, now);
    uint8_t mods = gd_modifier_mask_from_flags((CGEventFlags)ev->cg_flags);
    ctx.noop_flags_changed =
        ev->type == GD_EVT_FLAGS_CHANGED &&
        gd_relay_is_noop_flags_changed(&e->queue, mods);
    ctx.zero_delta_scroll = ev->type == GD_EVT_SCROLL_WHEEL &&
                            ev->scroll_dy == 0 && ev->scroll_dx == 0;

    gd_shape_reason reason = GD_SHAPE_OK;
    gd_decision d = gd_classify_event(&r.out_fields, &ctx, &reason);
    r.decision = d;
    r.reason = reason;

    switch (d) {
        case GD_DECIDE_RELAY: {
            if (!gd_force_lock_relay_allowed(&e->force_lock)) {
                e->counters.force_lock_denials++;
                r.force_locked = 1;
                r.decision = GD_DECIDE_PASS_UNTOUCHED;
                r.reason = GD_SHAPE_FORCE_LOCKED;
                break;
            }
            gd_safety_input sin;
            gd_safety_verdict sv = gd_safety_policy_check(&e->safety, &sin);
            e->last_safety = sin;
            e->last_safety_verdict = sv;
            if (sv != GD_SAFETY_ALLOW) {
                e->counters.safety_denials++;
                r.safety = sv;
                r.decision = GD_DECIDE_SAFETY_DENY;
                r.reason = gd_active_safety_reason(sv);
                r.consumed = 1;
                r.normalized = 0;
                break;
            }
            if (gd_active_enqueue_relay(e, ev, now, sink, &r) != 0) {
                r.decision = GD_DECIDE_OFFLINE_FAILOPEN;
                r.reason = GD_SHAPE_OFFLINE;
                r.consumed = 0;
                r.normalized = 0;
                break;
            }
            r.consumed = 1;
            r.normalized = 0;
            break;
        }
        case GD_DECIDE_PHYSICAL_TAKEOVER: {
            gd_active_force_lock(e, GD_FORCE_REASON_TAKEOVER, sink, now);
            e->counters.resets_takeover++;
            r.consumed = 0;
            r.normalized = 0;
            break;
        }
        case GD_DECIDE_OFFLINE_FAILOPEN: {
            gd_failsafe_action fa =
                gd_offline_failsafe(0, e->mouse_buttons != 0, e->kbd_held);
            if (fa.should_reset && (e->mouse_buttons != 0 || e->kbd_held)) {
                gd_active_reset_all(e, sink, now);
                e->counters.resets_offline++;
            }
            r.consumed = 0;
            r.normalized = 0;
            break;
        }
        case GD_DECIDE_PASS_NORMALIZE:
        case GD_DECIDE_DEFER:
        case GD_DECIDE_TUNNEL_KEEP:
        case GD_DECIDE_TUNNEL_STRIP:
        case GD_DECIDE_HELPER_NOOP: {
            r.normalized = gd_active_apply_passthrough(e, ev, now, &r);
            r.consumed = 0;
            break;
        }
        case GD_DECIDE_PASS_UNTOUCHED:
        default:
            r.consumed = 0;
            r.normalized = 0;
            break;
    }
    gd_active_register_reason_counter(e, r.reason);
    gd_active_finish_result(e, &r, out);
    return r.decision;
}
