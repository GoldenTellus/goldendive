// SPDX-License-Identifier: MIT
// gd_worker_policy.h — Live worker high-risk confirmation control state.
//
// The worker's control socket can toggle high-risk mode and confirmation
// requirements without restarting. This state overlays the live SafetyGate
// input: high-risk marks whitelisted relay candidates as high-risk, and a
// one-shot confirmation (3s TTL) marks exactly the next relay candidate as
// confirmed. Unavailable gate input is never upgraded; confirmations never
// override password/secure-input/lock denials.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_WORKER_POLICY_H
#define GD_WORKER_POLICY_H

#include "gd_safety_policy.h"

#include <stdint.h>

#define GD_WORKER_CONFIRM_TTL_USEC 3000000ULL

typedef struct {
    int require_confirmation; // policy: every relay candidate needs confirm
    int high_risk;            // state: whitelisted relay candidates are high-risk
    int confirm_pending;      // one-shot confirmation armed
    uint64_t confirm_expires_usec;
    uint64_t confirmations_consumed;
    uint64_t confirmations_expired;
} gd_worker_policy;

void gd_worker_policy_init(gd_worker_policy *p, int require_confirmation,
                           int high_risk);
void gd_worker_policy_set_require_confirmation(gd_worker_policy *p, int on);
void gd_worker_policy_set_high_risk(gd_worker_policy *p, int on);
void gd_worker_policy_confirm(gd_worker_policy *p, uint64_t now_usec);
void gd_worker_policy_clear_confirm(gd_worker_policy *p);
int gd_worker_policy_confirmation_pending(gd_worker_policy *p,
                                          uint64_t now_usec);
uint64_t gd_worker_policy_confirmation_remaining_ms(gd_worker_policy *p,
                                                    uint64_t now_usec);

// Overlay policy state onto a SafetyGate input snapshot. Returns 1 when a
// pending confirmation was consumed for this candidate, 0 otherwise, and -1
// when the gate input is unavailable (no confirmation is consumed and
// action_confirmed is forced to 0).
int gd_worker_policy_apply(gd_worker_policy *p, gd_safety_input *in,
                           uint64_t now_usec);

#endif // GD_WORKER_POLICY_H
