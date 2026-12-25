// SPDX-License-Identifier: MIT
// gd_active_enqueue.c — Relay decision -> bounded queue -> VHID report flush.

#include "gd_active_internal.h"

#include <string.h>

static int add_clamp(int a, int b) {
    int v = a + b;
    if (v > 32000) return 32000;
    if (v < -32000) return -32000;
    return v;
}

static uint8_t button_bit(int32_t type) {
    switch (type) {
        case GD_EVT_LEFT_DOWN:
        case GD_EVT_LEFT_UP:
            return GD_HID_BTN_LEFT;
        case GD_EVT_RIGHT_DOWN:
        case GD_EVT_RIGHT_UP:
            return GD_HID_BTN_RIGHT;
        case GD_EVT_OTHER_DOWN:
        case GD_EVT_OTHER_UP:
            return GD_HID_BTN_MIDDLE;
        default:
            return 0;
    }
}

static int is_mouse_down_type(int32_t type) {
    return type == GD_EVT_LEFT_DOWN || type == GD_EVT_RIGHT_DOWN ||
           type == GD_EVT_OTHER_DOWN;
}

static int is_move_type(int32_t type) {
    return type == GD_EVT_MOUSE_MOVED || type == GD_EVT_LEFT_DRAGGED ||
           type == GD_EVT_RIGHT_DRAGGED || type == GD_EVT_OTHER_DRAGGED;
}

static void lease_begin_or_renew(gd_active_engine *e, gd_lease_kind kind,
                                 int hold_ms, uint64_t now_usec) {
    if (hold_ms <= 0) return;
    if (gd_lease_active(&e->watchdog, kind, now_usec)) {
        gd_lease_renew(&e->watchdog, kind, hold_ms, now_usec);
    } else {
        gd_lease_begin(&e->watchdog, kind, hold_ms, now_usec);
    }
}

int gd_active_enqueue_relay(gd_active_engine *e, const gd_active_event *ev,
                            uint64_t now_usec, const gd_bridge_sink *sink,
                            gd_active_result *out) {
    if (!e || !ev) return -1;
    (void)out;
    gd_relay_item it;
    memset(&it, 0, sizeof(it));
    if (gd_event_is_keyboard(ev->type)) {
        if (ev->type == GD_EVT_KEY_DOWN) it.kind = GD_RELAY_KEY_DOWN;
        else if (ev->type == GD_EVT_KEY_UP) it.kind = GD_RELAY_KEY_UP;
        else it.kind = GD_RELAY_FLAGS;
        it.keycode = ev->keycode;
        it.cg_flags = ev->cg_flags;
        if (ev->type == GD_EVT_KEY_DOWN) {
            lease_begin_or_renew(e, GD_LEASE_KEYBOARD, ev->hold_ms, now_usec);
        }
        if (gd_relay_enqueue(&e->queue, &it) != 0) return 1;
        e->counters.relayed++;
        e->counters.relay_kbd++;
        return gd_active_flush(e, sink);
    }
    if (is_move_type(ev->type)) {
        it.kind = GD_RELAY_MOUSE_MOVE;
        it.x = ev->x;
        it.y = ev->y;
        if (gd_relay_enqueue(&e->queue, &it) != 0) {
            gd_active_sync_counters(e);
            return 1;
        }
        e->counters.relayed++;
        e->counters.relay_pointing++;
        return gd_active_flush(e, sink);
    }
    uint8_t bit = button_bit(ev->type);
    if (bit != 0) {
        int down = is_mouse_down_type(ev->type);
        it.kind = down ? GD_RELAY_MOUSE_DOWN : GD_RELAY_MOUSE_UP;
        it.button_bit = bit;
        if (down) lease_begin_or_renew(e, GD_LEASE_MOUSE, ev->hold_ms, now_usec);
        if (gd_relay_enqueue(&e->queue, &it) != 0) return 1;
        e->counters.relayed++;
        e->counters.relay_pointing++;
        return gd_active_flush(e, sink);
    }
    if (ev->type == GD_EVT_SCROLL_WHEEL) {
        int wy = (int)gd_clamp_int8((double)ev->scroll_dy, 20);
        int wx = (int)gd_clamp_int8((double)ev->scroll_dx, 20);
        e->counters.relayed++;
        if (e->last_scroll_usec != 0 &&
            now_usec < e->last_scroll_usec + GD_SCROLL_MIN_INTERVAL_USEC) {
            e->pending_wheel_y = add_clamp(e->pending_wheel_y, wy);
            e->pending_wheel_x = add_clamp(e->pending_wheel_x, wx);
            e->counters.scroll_deferred++;
            return gd_active_flush(e, sink);
        }
        it.kind = GD_RELAY_SCROLL;
        it.wheel_y = (int8_t)wy;
        it.wheel_x = (int8_t)wx;
        if (gd_relay_enqueue(&e->queue, &it) != 0) return 1;
        e->counters.relay_scroll++;
        e->last_scroll_usec = now_usec;
        return gd_active_flush(e, sink);
    }
    return 1;
}

int gd_active_flush(gd_active_engine *e, const gd_bridge_sink *sink) {
    if (!e) return -1;
    uint64_t now = e->now_usec;
    gd_relay_item it;
    while (gd_relay_dequeue(&e->queue, &it)) {
        int rc = 0;
        switch (it.kind) {
            case GD_RELAY_RESET_ALL: {
                if (sink && sink->reset_all) {
                    rc = sink->reset_all(sink->user);
                }
                gd_active_reset_local_state(e);
                gd_f42_clear(&e->f42);
                e->counters.resets++;
                break;
            }
            case GD_RELAY_KEY_DOWN:
            case GD_RELAY_KEY_UP:
            case GD_RELAY_FLAGS: {
                gd_relay_apply_kbd_state(&it, &e->kbd_explicit_mods,
                                         &e->kbd_mods, e->kbd_keys6);
                int held = gd_keys6_has_any(e->kbd_keys6) ||
                           e->kbd_explicit_mods != 0 || e->kbd_mods != 0;
                e->kbd_held = held;
                gd_watchdog_set_held_keyboard(&e->watchdog, held, now);
                if (!held) gd_lease_end(&e->watchdog, GD_LEASE_KEYBOARD);
                if (sink && sink->keyboard) {
                    gd_active_ensure_tunnel(e, now);
                    rc = sink->keyboard(sink->user, e->kbd_mods, e->kbd_keys6);
                    if (rc == 0) e->counters.relay_reports++;
                }
                break;
            }
            case GD_RELAY_MOUSE_DOWN:
            case GD_RELAY_MOUSE_UP: {
                if (it.kind == GD_RELAY_MOUSE_DOWN) {
                    e->mouse_buttons |= it.button_bit;
                } else {
                    e->mouse_buttons &= ~(uint32_t)it.button_bit;
                }
                gd_watchdog_set_held_mouse(&e->watchdog, e->mouse_buttons, now);
                if (e->mouse_buttons == 0) {
                    gd_lease_end(&e->watchdog, GD_LEASE_MOUSE);
                }
                gd_active_ensure_tunnel(e, now);
                if (sink && sink->pointing) {
                    rc = sink->pointing(sink->user, e->mouse_buttons, 0, 0, 0,
                                        0);
                    if (rc == 0) e->counters.relay_reports++;
                }
                break;
            }
            case GD_RELAY_SCROLL: {
                gd_active_ensure_tunnel(e, now);
                if (sink && sink->pointing) {
                    rc = sink->pointing(sink->user, e->mouse_buttons, 0, 0,
                                        it.wheel_y, it.wheel_x);
                    if (rc == 0) e->counters.relay_reports++;
                }
                break;
            }
            case GD_RELAY_MOUSE_MOVE: {
                rc = gd_active_emit_move(e, sink, it.x, it.y, now);
                break;
            }
            default:
                break;
        }
        if (rc != 0) {
            gd_active_on_backend_failure(e, now);
            gd_active_sync_counters(e);
            return -1;
        }
    }
    gd_active_sync_counters(e);
    e->last_flush_usec = now;
    return 0;
}
