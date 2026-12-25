// SPDX-License-Identifier: MIT
// gd_active_emit.c — Report emission, cursor convergence and backend failure.

#include "gd_active_internal.h"

#include <math.h>
#include <string.h>

void gd_active_reset_local_state(gd_active_engine *e) {
    if (!e) return;
    e->mouse_buttons = 0;
    e->kbd_held = 0;
    e->kbd_mods = 0;
    e->kbd_explicit_mods = 0;
    memset(e->kbd_keys6, 0, sizeof(e->kbd_keys6));
    e->watchdog.buttons_mask = 0;
    e->watchdog.kbd_held = 0;
    if (e->watchdog.lease_kind != GD_LEASE_NONE) {
        e->watchdog.lease_kind = GD_LEASE_NONE;
        e->watchdog.lease_expire_usec = 0;
    }
    e->cursor_pending = 0;
    gd_cursor_cancel(&e->cursor);
    e->pending_wheel_y = 0;
    e->pending_wheel_x = 0;
}

void gd_active_on_backend_failure(gd_active_engine *e, uint64_t now_usec) {
    if (!e) return;
    e->backend_ready = 0;
    e->counters.bridge_failures++;
    gd_degraded_inc(&e->degraded, GD_DEGRADED_BACKEND_OFFLINE);
    e->watchdog.recovery_reset = 1;
    gd_active_reset_local_state(e);
    e->now_usec = now_usec;
    gd_relay_enqueue_reset_all(&e->queue);
}

void gd_active_ensure_tunnel(gd_active_engine *e, uint64_t now_usec) {
    if (!e || e->cfg.f42_token == 0) return;
    if (gd_f42_carry(&e->f42) == 0 || !gd_f42_active(&e->f42, now_usec)) {
        gd_f42_set(&e->f42, e->cfg.f42_token, now_usec);
    } else {
        gd_f42_refresh(&e->f42, now_usec);
    }
}

static int pointer_report(gd_active_engine *e, const gd_bridge_sink *sink,
                          int8_t dx, int8_t dy, int8_t wy, int8_t wx,
                          uint64_t now_usec) {
    gd_active_ensure_tunnel(e, now_usec);
    if (!sink || !sink->pointing) return 0;
    if (sink->pointing(sink->user, e->mouse_buttons, dx, dy, wy, wx) != 0) {
        return -1;
    }
    e->counters.relay_reports++;
    return 0;
}

static int do_warp(gd_active_engine *e, const gd_bridge_sink *sink,
                   double tx, double ty, double ax, double ay,
                   uint64_t now_usec) {
    if (e->cfg.warp_fallback && sink && sink->warp) {
        if (sink->warp(sink->user, tx, ty) != 0) return -1;
        e->counters.warp_fallbacks++;
        e->cursor_x = tx;
        e->cursor_y = ty;
        return 0;
    }
    int8_t dx = (int8_t)gd_clamp_int8(tx - ax, 127);
    int8_t dy = (int8_t)gd_clamp_int8(ty - ay, 127);
    if (dx == 0 && dy == 0) {
        e->cursor_x = ax;
        e->cursor_y = ay;
        return 0;
    }
    if (pointer_report(e, sink, dx, dy, 0, 0, now_usec) != 0) return -1;
    e->counters.cursor_steps++;
    e->cursor_x = ax + (double)dx;
    e->cursor_y = ay + (double)dy;
    return 0;
}

int gd_active_advance_cursor(gd_active_engine *e, const gd_bridge_sink *sink,
                             uint64_t now_usec) {
    if (!e || !e->cursor_pending) return 0;
    double ax = e->cursor_x;
    double ay = e->cursor_y;
    if (sink && sink->cursor_pos &&
        sink->cursor_pos(sink->user, &ax, &ay) == 0) {
        e->cursor_x = ax;
        e->cursor_y = ay;
    }
    int8_t dx = 0, dy = 0;
    double wx = 0, wy = 0;
    gd_cursor_status st = gd_cursor_step(&e->cursor, ax, ay, now_usec, &dx, &dy,
                                         &wx, &wy);
    if (st == GD_CURSOR_WAIT) return 0;
    if (st == GD_CURSOR_DONE) {
        e->cursor_pending = 0;
        e->cursor_x = ax;
        e->cursor_y = ay;
        return 0;
    }
    if (st == GD_CURSOR_WARP) {
        e->cursor_pending = 0;
        return do_warp(e, sink, wx, wy, ax, ay, now_usec);
    }
    if (pointer_report(e, sink, dx, dy, 0, 0, now_usec) != 0) return -1;
    e->counters.cursor_steps++;
    e->cursor_x = ax + (double)dx;
    e->cursor_y = ay + (double)dy;
    return 0;
}

static int converge_sync(gd_active_engine *e, const gd_bridge_sink *sink,
                         double ax, double ay, double tx, double ty,
                         uint64_t now_usec) {
    for (int i = 0; i < GD_CURSOR_MAX_STEPS + 1; i++) {
        int8_t dx = 0, dy = 0;
        double wx = 0, wy = 0;
        uint64_t step_now =
            now_usec + (uint64_t)i * GD_CURSOR_STEP_INTERVAL_USEC;
        gd_cursor_status st = gd_cursor_step(&e->cursor, ax, ay, step_now, &dx,
                                             &dy, &wx, &wy);
        if (st == GD_CURSOR_DONE) break;
        if (st == GD_CURSOR_WAIT) continue;
        if (st == GD_CURSOR_WARP) {
            if (do_warp(e, sink, wx, wy, ax, ay, step_now) != 0) return -1;
            ax = e->cursor_x;
            ay = e->cursor_y;
            break;
        }
        if (pointer_report(e, sink, dx, dy, 0, 0, step_now) != 0) return -1;
        e->counters.cursor_steps++;
        ax += (double)dx;
        ay += (double)dy;
        if (sink && sink->cursor_pos) {
            double px = ax, py = ay;
            if (sink->cursor_pos(sink->user, &px, &py) == 0) {
                ax = px;
                ay = py;
            }
        }
    }
    e->cursor_x = ax;
    e->cursor_y = ay;
    if (fabs(ax - tx) <= GD_CURSOR_TOLERANCE_PX &&
        fabs(ay - ty) <= GD_CURSOR_TOLERANCE_PX) {
        e->cursor_pending = 0;
    } else {
        gd_cursor_begin(&e->cursor, ax, ay, tx, ty, now_usec);
        e->cursor_pending = 1;
    }
    return 0;
}

int gd_active_emit_move(gd_active_engine *e, const gd_bridge_sink *sink,
                        double tx, double ty, uint64_t now_usec) {
    if (!e) return 0;
    double ax = e->cursor_x;
    double ay = e->cursor_y;
    int known = e->cursor_known;
    if (!known && sink && sink->cursor_pos &&
        sink->cursor_pos(sink->user, &ax, &ay) == 0) {
        e->cursor_x = ax;
        e->cursor_y = ay;
        e->cursor_known = 1;
        known = 1;
    }
    if (!known) {
        // First move without a position reference: adopt the target without
        // synthesizing an absolute jump.
        e->cursor_x = tx;
        e->cursor_y = ty;
        e->cursor_known = 1;
        e->cursor_pending = 0;
        return 0;
    }
    double adx = fabs(tx - ax);
    double ady = fabs(ty - ay);
    if (adx <= 0.5 && ady <= 0.5) {
        e->cursor_x = tx;
        e->cursor_y = ty;
        e->cursor_pending = 0;
        return 0;
    }
    e->cursor_target_x = tx;
    e->cursor_target_y = ty;
    gd_cursor_begin(&e->cursor, ax, ay, tx, ty, now_usec);
    if (adx > e->cfg.warp_threshold_px || ady > e->cfg.warp_threshold_px ||
        gd_cursor_needs_warp(&e->cursor, ax, ay)) {
        e->cursor_pending = 0;
        return do_warp(e, sink, tx, ty, ax, ay, now_usec);
    }
    if (e->cfg.converge_sync) {
        return converge_sync(e, sink, ax, ay, tx, ty, now_usec);
    }
    e->cursor_pending = 1;
    return gd_active_advance_cursor(e, sink, now_usec);
}
