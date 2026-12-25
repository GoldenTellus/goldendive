// SPDX-License-Identifier: MIT
// gd_worker_live.h — shared live-worker context for control callbacks.

#ifndef GD_WORKER_LIVE_H
#define GD_WORKER_LIVE_H

#include "gd_worker.h"
#include "gd_worker_policy.h"

typedef struct {
    const gd_worker_opts *o;
    gd_active_engine *engine;
    const gd_bridge_sink *sink;
    gd_active_runtime *rt;
    gd_bridge_client *bridge;
    gd_audit_log *audit;
    gd_active_taps *taps;
    const char *control_path;
    gd_worker_policy policy;
    char detail[160];
    volatile int quit;
} live_ctx;

void gd_worker_control_ops_init(gd_control_ops *ops, live_ctx *ctx);
int gd_worker_live_safety_query(void *user, gd_safety_input *out);

#endif // GD_WORKER_LIVE_H
