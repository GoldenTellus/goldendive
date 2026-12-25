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
    gd_active_reset_all(c->engine, c->sink, now_usec());
    return 0;
}

static int ctx_quit(void *user) {
    live_ctx *c = (live_ctx *)user;
    c->quit = 1;
    if (c->taps) gd_active_taps_stop(c->taps);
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
    ops->user = ctx;
}
