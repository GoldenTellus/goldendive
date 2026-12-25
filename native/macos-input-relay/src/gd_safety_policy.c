// SPDX-License-Identifier: MIT
// gd_safety_policy.c — Active SafetyGate policy (pure evaluation).

#include "gd_safety_policy.h"

#include <string.h>

void gd_safety_policy_init(gd_safety_policy *p) {
    if (!p) return;
    memset(p, 0, sizeof(*p));
    p->enabled = 1;
    p->fail_closed = 1;
}

gd_safety_verdict gd_safety_evaluate(const gd_safety_policy *p,
                                     const gd_safety_input *in) {
    if (!p || !p->enabled) return GD_SAFETY_ALLOW;
    if (!in || !in->available) {
        return p->fail_closed ? GD_SAFETY_DENY_UNAVAILABLE : GD_SAFETY_ALLOW;
    }
    if (in->screen_locked) return GD_SAFETY_DENY_SCREEN_LOCKED;
    if (in->secure_event_input) return GD_SAFETY_DENY_SECURE_INPUT;
    if (in->focused_is_password) return GD_SAFETY_DENY_PASSWORD;
    if (in->focused_is_secure_field) return GD_SAFETY_DENY_SECURE_FIELD;
    // High-risk fails closed: unconfirmed high-risk relay is denied, while a
    // one-shot confirmation permits the single candidate it was issued for.
    if (in->high_risk && !in->action_confirmed) {
        return GD_SAFETY_DENY_HIGH_RISK;
    }
    if (p->require_confirmation && !in->action_confirmed) {
        return GD_SAFETY_DENY_UNCONFIRMED;
    }
    return GD_SAFETY_ALLOW;
}

gd_safety_verdict gd_safety_policy_check(const gd_safety_policy *p,
                                         gd_safety_input *out_input) {
    if (!p || !p->enabled) return GD_SAFETY_ALLOW;
    gd_safety_input in;
    memset(&in, 0, sizeof(in));
    if (!p->query || p->query(p->user, &in) != 0) {
        in.available = 0;
    }
    if (out_input) *out_input = in;
    return gd_safety_evaluate(p, &in);
}

const char *gd_safety_verdict_name(gd_safety_verdict v) {
    switch (v) {
        case GD_SAFETY_ALLOW: return "allow";
        case GD_SAFETY_DENY_PASSWORD: return "deny_password_field";
        case GD_SAFETY_DENY_SECURE_FIELD: return "deny_secure_field";
        case GD_SAFETY_DENY_SECURE_INPUT: return "deny_secure_input";
        case GD_SAFETY_DENY_SCREEN_LOCKED: return "deny_screen_locked";
        case GD_SAFETY_DENY_HIGH_RISK: return "deny_high_risk";
        case GD_SAFETY_DENY_UNCONFIRMED: return "deny_unconfirmed";
        case GD_SAFETY_DENY_UNAVAILABLE: return "deny_gate_unavailable";
        default: return "unknown";
    }
}

int gd_safety_verdict_blocks(gd_safety_verdict v) {
    return v != GD_SAFETY_ALLOW;
}
