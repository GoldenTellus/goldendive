// SPDX-License-Identifier: MIT
// gd_force_lock.h — Force-lock state machine hooks for the active relay.
//
// A force lock is a fail-safe gate: while locked the engine never relays
// synthetic input (native passthrough stays intact) and held VHID state must
// be reset before the lock is acknowledged. Locking can be requested by
// physical takeover, offline backend, watchdog recovery, the SafetyGate or an
// owner control command; release is explicit (or timeout for transient
// safety reasons) and also requires a reset acknowledgement.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_FORCE_LOCK_H
#define GD_FORCE_LOCK_H

#include <stdint.h>

#define GD_FORCE_LOCK_ACK_TIMEOUT_USEC 2000000ULL
#define GD_FORCE_LOCK_HOLD_USEC        2000000ULL

typedef enum {
    GD_FORCE_UNLOCKED = 0,
    GD_FORCE_LOCK_REQUESTED,
    GD_FORCE_LOCKED,
    GD_FORCE_RELEASE_PENDING,
} gd_force_state;

typedef enum {
    GD_FORCE_REASON_NONE = 0,
    GD_FORCE_REASON_TAKEOVER,
    GD_FORCE_REASON_OFFLINE,
    GD_FORCE_REASON_WATCHDOG,
    GD_FORCE_REASON_SAFETY,
    GD_FORCE_REASON_SCREEN_LOCK,
    GD_FORCE_REASON_USER,
} gd_force_reason;

typedef struct {
    gd_force_state state;
    gd_force_reason reason;
    uint64_t since_usec;
    uint64_t lock_deadline_usec;
} gd_force_lock;

void gd_force_lock_init(gd_force_lock *f);

// Request a lock. Returns 1 if the state changed. Idempotent while already
// locked/requested.
int gd_force_lock_request(gd_force_lock *f, gd_force_reason reason,
                          uint64_t now_usec);

// Acknowledge a reset attempt. In LOCK_REQUESTED a successful reset moves to
// LOCKED; in RELEASE_PENDING a successful reset moves to UNLOCKED. A failed
// reset keeps the pending state (stays fail-safe).
int gd_force_lock_reset_ack(gd_force_lock *f, int reset_ok, uint64_t now_usec);

// Begin explicit release (LOCKED -> RELEASE_PENDING). Returns 1 on change.
int gd_force_lock_release(gd_force_lock *f, uint64_t now_usec);

// Tick timeout policy. Transient reasons auto-release after the hold period;
// user/screen-lock/safety locks remain until explicit release. A pending
// request without reset ack becomes LOCKED (relay remains blocked).
int gd_force_lock_tick(gd_force_lock *f, uint64_t now_usec);

int gd_force_lock_relay_allowed(const gd_force_lock *f);
int gd_force_lock_needs_reset(const gd_force_lock *f);
const char *gd_force_state_name(gd_force_state s);
const char *gd_force_reason_name(gd_force_reason r);

#endif // GD_FORCE_LOCK_H
