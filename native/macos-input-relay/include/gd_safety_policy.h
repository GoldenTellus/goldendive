// SPDX-License-Identifier: MIT
// gd_safety_policy.h — Small active SafetyGate policy interface for the relay.
//
// Before a synthetic event is relayed, the active engine asks this policy for
// a verdict. The policy is intentionally narrow: it refuses relay while a
// password/secure field is focused, secure event input is active, the screen
// is locked, or a high-risk/unconfirmed action is reported. High-risk fails
// closed unless the action carries an explicit one-shot confirmation; other
// denials always take precedence. It never reads AXValue or any text; runtime
// callers only supply focused-element metadata (role/subrole) plus OS
// secure-input/session flags. Missing query support is fail-closed unless the
// owner explicitly disables the gate.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_SAFETY_POLICY_H
#define GD_SAFETY_POLICY_H

typedef enum {
    GD_SAFETY_ALLOW = 0,
    GD_SAFETY_DENY_PASSWORD,
    GD_SAFETY_DENY_SECURE_FIELD,
    GD_SAFETY_DENY_SECURE_INPUT,
    GD_SAFETY_DENY_SCREEN_LOCKED,
    GD_SAFETY_DENY_HIGH_RISK,
    GD_SAFETY_DENY_UNCONFIRMED,
    GD_SAFETY_DENY_UNAVAILABLE,
} gd_safety_verdict;

// Context snapshot. `available` is 0 when the runtime could not determine the
// focused-field/session state; `fail_closed` then denies relay.
typedef struct {
    int available;
    int secure_event_input;
    int focused_is_password;
    int focused_is_secure_field;
    int screen_locked;
    int high_risk;        // fail closed unless action_confirmed is set
    int action_confirmed; // one-shot confirmation for this relay candidate
} gd_safety_input;

typedef struct {
    int enabled;              // default 1
    int fail_closed;          // default 1
    int require_confirmation; // default 0; app may opt in for mutating actions
    int (*query)(void *user, gd_safety_input *out);
    void *user;
} gd_safety_policy;

void gd_safety_policy_init(gd_safety_policy *p);
gd_safety_verdict gd_safety_evaluate(const gd_safety_policy *p,
                                     const gd_safety_input *in);
// Query the configured source (if any) and evaluate. Query failure is treated
// as available=0 and therefore denied when fail_closed is set.
gd_safety_verdict gd_safety_policy_check(const gd_safety_policy *p,
                                         gd_safety_input *out_input);
const char *gd_safety_verdict_name(gd_safety_verdict v);
int gd_safety_verdict_blocks(gd_safety_verdict v);

#endif // GD_SAFETY_POLICY_H
