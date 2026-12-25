// SPDX-License-Identifier: MIT
// gd_worker_policy.c — Live worker high-risk confirmation control state.

#include "gd_worker_policy.h"

#include <string.h>

void gd_worker_policy_init(gd_worker_policy *p, int require_confirmation,
                           int high_risk) {
    if (!p) return;
    memset(p, 0, sizeof(*p));
    p->require_confirmation = require_confirmation ? 1 : 0;
    p->high_risk = high_risk ? 1 : 0;
}

void gd_worker_policy_set_require_confirmation(gd_worker_policy *p, int on) {
    if (!p) return;
    p->require_confirmation = on ? 1 : 0;
}

void gd_worker_policy_set_high_risk(gd_worker_policy *p, int on) {
    if (!p) return;
    p->high_risk = on ? 1 : 0;
}

void gd_worker_policy_confirm(gd_worker_policy *p, uint64_t now_usec) {
    if (!p) return;
    p->confirm_pending = 1;
    p->confirm_expires_usec = now_usec + GD_WORKER_CONFIRM_TTL_USEC;
}

void gd_worker_policy_clear_confirm(gd_worker_policy *p) {
    if (!p) return;
    p->confirm_pending = 0;
    p->confirm_expires_usec = 0;
}

static int expire_if_needed(gd_worker_policy *p, uint64_t now_usec) {
    if (!p || !p->confirm_pending) return 0;
    if (now_usec < p->confirm_expires_usec) return 1;
    p->confirm_pending = 0;
    p->confirm_expires_usec = 0;
    p->confirmations_expired++;
    return 0;
}

int gd_worker_policy_confirmation_pending(gd_worker_policy *p,
                                          uint64_t now_usec) {
    return expire_if_needed(p, now_usec);
}

uint64_t gd_worker_policy_confirmation_remaining_ms(gd_worker_policy *p,
                                                    uint64_t now_usec) {
    if (!expire_if_needed(p, now_usec)) return 0;
    return (p->confirm_expires_usec - now_usec + 999ULL) / 1000ULL;
}

int gd_worker_policy_apply(gd_worker_policy *p, gd_safety_input *in,
                           uint64_t now_usec) {
    if (!p || !in) return -1;
    in->action_confirmed = 0;
    if (!in->available) {
        if (p->high_risk) in->high_risk = 1;
        return -1; // fail closed; never grant confirmation when unavailable
    }
    if (p->high_risk) in->high_risk = 1;
    if (expire_if_needed(p, now_usec)) {
        in->action_confirmed = 1;
        p->confirm_pending = 0;
        p->confirm_expires_usec = 0;
        p->confirmations_consumed++;
        return 1;
    }
    return 0;
}
