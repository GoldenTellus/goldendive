// SPDX-License-Identifier: MIT
// gd_force_lock.c — Force-lock state machine (pure).

#include "gd_force_lock.h"

#include <string.h>

void gd_force_lock_init(gd_force_lock *f) {
    if (!f) return;
    memset(f, 0, sizeof(*f));
    f->state = GD_FORCE_UNLOCKED;
    f->reason = GD_FORCE_REASON_NONE;
}

static int reason_is_transient(gd_force_reason r) {
    return r == GD_FORCE_REASON_TAKEOVER || r == GD_FORCE_REASON_OFFLINE ||
           r == GD_FORCE_REASON_WATCHDOG;
}

int gd_force_lock_request(gd_force_lock *f, gd_force_reason reason,
                          uint64_t now_usec) {
    if (!f) return 0;
    if (f->state == GD_FORCE_LOCK_REQUESTED || f->state == GD_FORCE_LOCKED) {
        return 0;
    }
    f->state = GD_FORCE_LOCK_REQUESTED;
    f->reason = reason;
    f->since_usec = now_usec;
    f->lock_deadline_usec = reason_is_transient(reason)
                                ? now_usec + GD_FORCE_LOCK_HOLD_USEC
                                : 0;
    return 1;
}

int gd_force_lock_reset_ack(gd_force_lock *f, int reset_ok, uint64_t now_usec) {
    if (!f) return 0;
    if (!reset_ok) return 0;
    if (f->state == GD_FORCE_LOCK_REQUESTED) {
        f->state = GD_FORCE_LOCKED;
        f->since_usec = now_usec;
        if (reason_is_transient(f->reason)) {
            f->lock_deadline_usec = now_usec + GD_FORCE_LOCK_HOLD_USEC;
        }
        return 1;
    }
    if (f->state == GD_FORCE_RELEASE_PENDING) {
        f->state = GD_FORCE_UNLOCKED;
        f->reason = GD_FORCE_REASON_NONE;
        f->since_usec = now_usec;
        f->lock_deadline_usec = 0;
        return 1;
    }
    return 0;
}

int gd_force_lock_release(gd_force_lock *f, uint64_t now_usec) {
    if (!f) return 0;
    if (f->state == GD_FORCE_UNLOCKED) return 0;
    if (f->state == GD_FORCE_RELEASE_PENDING) return 0;
    f->state = GD_FORCE_RELEASE_PENDING;
    f->since_usec = now_usec;
    f->lock_deadline_usec = 0;
    return 1;
}

int gd_force_lock_tick(gd_force_lock *f, uint64_t now_usec) {
    if (!f) return 0;
    if (f->state == GD_FORCE_LOCK_REQUESTED &&
        f->since_usec != 0 &&
        now_usec >= f->since_usec + GD_FORCE_LOCK_ACK_TIMEOUT_USEC) {
        // Reset acknowledgement never arrived; stay locked (fail-safe).
        f->state = GD_FORCE_LOCKED;
        if (reason_is_transient(f->reason)) {
            f->lock_deadline_usec = now_usec + GD_FORCE_LOCK_HOLD_USEC;
        }
        return 1;
    }
    if (f->state == GD_FORCE_LOCKED && f->lock_deadline_usec != 0 &&
        now_usec >= f->lock_deadline_usec && reason_is_transient(f->reason)) {
        f->state = GD_FORCE_RELEASE_PENDING;
        f->lock_deadline_usec = 0;
        return 1;
    }
    return 0;
}

int gd_force_lock_relay_allowed(const gd_force_lock *f) {
    if (!f) return 0;
    return f->state == GD_FORCE_UNLOCKED;
}

int gd_force_lock_needs_reset(const gd_force_lock *f) {
    if (!f) return 0;
    return f->state == GD_FORCE_LOCK_REQUESTED ||
           f->state == GD_FORCE_RELEASE_PENDING;
}

const char *gd_force_state_name(gd_force_state s) {
    switch (s) {
        case GD_FORCE_UNLOCKED: return "unlocked";
        case GD_FORCE_LOCK_REQUESTED: return "lock_requested";
        case GD_FORCE_LOCKED: return "locked";
        case GD_FORCE_RELEASE_PENDING: return "release_pending";
        default: return "unknown";
    }
}

const char *gd_force_reason_name(gd_force_reason r) {
    switch (r) {
        case GD_FORCE_REASON_NONE: return "none";
        case GD_FORCE_REASON_TAKEOVER: return "takeover";
        case GD_FORCE_REASON_OFFLINE: return "offline";
        case GD_FORCE_REASON_WATCHDOG: return "watchdog";
        case GD_FORCE_REASON_SAFETY: return "safety";
        case GD_FORCE_REASON_SCREEN_LOCK: return "screen_lock";
        case GD_FORCE_REASON_USER: return "user";
        default: return "unknown";
    }
}
