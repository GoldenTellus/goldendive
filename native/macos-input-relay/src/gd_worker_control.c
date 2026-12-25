// SPDX-License-Identifier: MIT
// gd_worker_control.c — Control-socket callbacks for the live worker.

#include "gd_worker_live.h"

#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static uint64_t now_usec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000ULL + (uint64_t)(ts.tv_nsec / 1000);
}

static int ctx_status_json(void *user, char *out, size_t cap) {
    live_ctx *c = (live_ctx *)user;
    char *buf = NULL;
    size_t len = 0;
    FILE *mem = open_memstream(&buf, &len);
    if (!mem) return -1;
    gd_status_snapshot snap;
    gd_worker_fill_status(&snap, c->o, c->rt, c->bridge, c->audit, c->taps,
                          c->control_path, "run", c->detail);
    uint64_t now = now_usec();
    snap.safety_require_confirmation = c->policy.require_confirmation ? 1 : 0;
    snap.safety_high_risk = c->policy.high_risk ? 1 : 0;
    snap.safety_confirmation_pending =
        gd_worker_policy_confirmation_pending(&c->policy, now);
    snap.safety_confirmation_remaining_ms =
        gd_worker_policy_confirmation_remaining_ms(&c->policy, now);
    gd_status_write_json(mem, &snap, c->engine);
    fclose(mem);
    int rc = -1;
    if (buf && len + 1 < cap) {
        memcpy(out, buf, len);
        out[len] = '\0';
        rc = 0;
    }
    free(buf);
    return rc;
}

static int ctx_disarm(void *user) {
    live_ctx *c = (live_ctx *)user;
    gd_worker_policy_clear_confirm(&c->policy);
    gd_active_force_lock(c->engine, GD_FORCE_REASON_USER, c->sink, now_usec());
    return 0;
}

static int ctx_resume(void *user) {
    live_ctx *c = (live_ctx *)user;
    gd_active_force_release(c->engine, c->sink, now_usec());
    return 0;
}

static int ctx_reset(void *user) {
    live_ctx *c = (live_ctx *)user;
    gd_worker_policy_clear_confirm(&c->policy);
    gd_active_reset_all(c->engine, c->sink, now_usec());
    return 0;
}

static int ctx_quit(void *user) {
    live_ctx *c = (live_ctx *)user;
    gd_worker_policy_clear_confirm(&c->policy);
    c->quit = 1;
    if (c->taps) gd_active_taps_stop(c->taps);
    return 0;
}

static int ctx_set_high_risk(void *user, int on) {
    live_ctx *c = (live_ctx *)user;
    gd_worker_policy_set_high_risk(&c->policy, on);
    return 0;
}

static int ctx_set_require_confirmation(void *user, int on) {
    live_ctx *c = (live_ctx *)user;
    gd_worker_policy_set_require_confirmation(&c->policy, on);
    if (c->engine) c->engine->safety.require_confirmation = on ? 1 : 0;
    return 0;
}

static int ctx_confirm(void *user) {
    live_ctx *c = (live_ctx *)user;
    gd_worker_policy_confirm(&c->policy, now_usec());
    return 0;
}

// Live SafetyGate query: OS metadata first, then control-plane overlay. Base
// OS queries never mark actions confirmed. If the OS query is unavailable the
// wrapper returns failure with available=0 so no confirmation can fake allow.
int gd_worker_live_safety_query(void *user, gd_safety_input *out) {
    live_ctx *c = (live_ctx *)user;
    if (!c || !out) return -1;
    int rc = gd_active_runtime_safety_query(c->rt, out);
    if (rc != 0 || !out->available) {
        out->available = 0;
        out->action_confirmed = 0;
        (void)gd_worker_policy_apply(&c->policy, out, now_usec());
        return -1;
    }
    (void)gd_worker_policy_apply(&c->policy, out, now_usec());
    return 0;
}

void gd_worker_control_ops_init(gd_control_ops *ops, live_ctx *ctx) {
    if (!ops) return;
    memset(ops, 0, sizeof(*ops));
    ops->status_json = ctx_status_json;
    ops->disarm = ctx_disarm;
    ops->resume = ctx_resume;
    ops->reset = ctx_reset;
    ops->quit = ctx_quit;
    ops->set_high_risk = ctx_set_high_risk;
    ops->set_require_confirmation = ctx_set_require_confirmation;
    ops->confirm = ctx_confirm;
    ops->user = ctx;
}
