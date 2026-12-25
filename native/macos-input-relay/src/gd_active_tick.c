// SPDX-License-Identifier: MIT
// gd_active_tick.c — Periodic watchdog/cursor/scroll/force-lock handling and
// explicit reset/force-lock/exit hooks for the active engine.

#include "gd_active_internal.h"

#include <string.h>

void gd_active_tick(gd_active_engine *e, const gd_bridge_sink *sink,
                    uint64_t now_usec) {
    if (!e) return;
    e->now_usec = now_usec;

    // Deferred scroll ticks obey the 14ms wheel budget.
    if ((e->pending_wheel_y != 0 || e->pending_wheel_x != 0) &&
        (e->last_scroll_usec == 0 ||
         now_usec >= e->last_scroll_usec + GD_SCROLL_MIN_INTERVAL_USEC)) {
        gd_relay_item it;
        memset(&it, 0, sizeof(it));
        it.kind = GD_RELAY_SCROLL;
        it.wheel_y = (int8_t)gd_clamp_int8((double)e->pending_wheel_y, 20);
        it.wheel_x = (int8_t)gd_clamp_int8((double)e->pending_wheel_x, 20);
        e->pending_wheel_y = 0;
        e->pending_wheel_x = 0;
        e->last_scroll_usec = now_usec;
        if (it.wheel_y != 0 || it.wheel_x != 0) {
            e->counters.relayed++;
            e->counters.relay_scroll++;
            gd_relay_enqueue(&e->queue, &it);
            gd_active_flush(e, sink);
        }
    }

    if (e->cursor_pending && !e->cfg.converge_sync) {
        gd_active_advance_cursor(e, sink, now_usec);
    }

    gd_watchdog_action act;
    gd_watchdog_tick(&e->watchdog, now_usec, &act);
    if (act.release_mouse) {
        e->mouse_buttons = 0;
        gd_watchdog_set_held_mouse(&e->watchdog, 0, now_usec);
        if (sink && sink->pointing) {
            gd_active_ensure_tunnel(e, now_usec);
            gd_f42_rearm_for_watchdog(&e->f42, now_usec);
            if (sink->pointing(sink->user, 0, 0, 0, 0, 0) == 0) {
                e->counters.relay_reports++;
            } else {
                gd_active_on_backend_failure(e, now_usec);
            }
        }
        e->counters.watchdog_mouse_releases++;
    }
    if (act.release_keyboard) {
        e->kbd_held = 0;
        e->kbd_mods = 0;
        e->kbd_explicit_mods = 0;
        memset(e->kbd_keys6, 0, sizeof(e->kbd_keys6));
        gd_watchdog_set_held_keyboard(&e->watchdog, 0, now_usec);
        if (sink && sink->keyboard) {
            uint8_t empty[GD_RELAY_KEYS6] = {0};
            gd_active_ensure_tunnel(e, now_usec);
            gd_f42_rearm_for_watchdog(&e->f42, now_usec);
            if (sink->keyboard(sink->user, 0, empty) == 0) {
                e->counters.relay_reports++;
            } else {
                gd_active_on_backend_failure(e, now_usec);
            }
        }
        e->counters.watchdog_kbd_releases++;
    }

    // Deferred recovery: flush the queued reset barrier once backend is back.
    if (e->backend_ready && e->watchdog.recovery_reset) {
        if (gd_active_flush(e, sink) == 0) {
            gd_watchdog_clear_recovery(&e->watchdog);
            e->counters.resets_recovery++;
            if (gd_force_lock_needs_reset(&e->force_lock)) {
                gd_force_lock_reset_ack(&e->force_lock, 1, now_usec);
            }
        }
    }

    if (gd_force_lock_tick(&e->force_lock, now_usec)) {
        if (e->force_lock.state == GD_FORCE_RELEASE_PENDING) {
            gd_relay_enqueue_reset_all(&e->queue);
            int rc = gd_active_flush(e, sink);
            gd_force_lock_reset_ack(&e->force_lock, rc == 0, now_usec);
            if (rc != 0) e->watchdog.recovery_reset = 1;
        }
    }

    if (gd_f42_carry(&e->f42) != 0 && !gd_f42_active(&e->f42, now_usec)) {
        gd_f42_clear(&e->f42);
    }
    gd_active_sync_counters(e);
}

void gd_active_force_lock(gd_active_engine *e, gd_force_reason reason,
                          const gd_bridge_sink *sink, uint64_t now_usec) {
    if (!e) return;
    int changed = gd_force_lock_request(&e->force_lock, reason, now_usec);
    if (changed) e->counters.force_locks++;
    if (!changed && !gd_force_lock_needs_reset(&e->force_lock)) return;
    gd_relay_enqueue_reset_all(&e->queue);
    int rc = gd_active_flush(e, sink);
    if (gd_force_lock_needs_reset(&e->force_lock)) {
        gd_force_lock_reset_ack(&e->force_lock, rc == 0, now_usec);
        if (rc != 0) e->watchdog.recovery_reset = 1;
    }
}

void gd_active_force_release(gd_active_engine *e, const gd_bridge_sink *sink,
                             uint64_t now_usec) {
    if (!e) return;
    if (!gd_force_lock_release(&e->force_lock, now_usec)) return;
    gd_relay_enqueue_reset_all(&e->queue);
    int rc = gd_active_flush(e, sink);
    gd_force_lock_reset_ack(&e->force_lock, rc == 0, now_usec);
    if (rc != 0) e->watchdog.recovery_reset = 1;
}

void gd_active_reset_all(gd_active_engine *e, const gd_bridge_sink *sink,
                         uint64_t now_usec) {
    if (!e) return;
    e->now_usec = now_usec;
    gd_relay_enqueue_reset_all(&e->queue);
    gd_active_flush(e, sink);
}

void gd_active_backend_failed(gd_active_engine *e, uint64_t now_usec) {
    if (!e) return;
    e->now_usec = now_usec;
    gd_active_on_backend_failure(e, now_usec);
    gd_active_sync_counters(e);
}

void gd_active_exit_reset(gd_active_engine *e, const gd_bridge_sink *sink) {
    if (!e) return;
    gd_relay_enqueue_reset_all(&e->queue);
    gd_active_flush(e, sink);
    e->counters.resets_exit++;
    gd_f42_clear(&e->f42);
}
