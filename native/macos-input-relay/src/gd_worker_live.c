// SPDX-License-Identifier: MIT
// gd_worker_live.c — real active 5-tap worker (--run), with control socket.

#include "gd_worker.h"
#include "gd_worker_live.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static uint64_t now_usec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000ULL + (uint64_t)(ts.tv_nsec / 1000);
}

static int fail(const gd_worker_opts *o, const char *err) {
    if (o->json) {
        printf("{\"schema\":\"goldendive.input-relay.run.v1\",\"ok\":false,"
               "\"error\":\"%s\"}\n", err ? err : "error");
    } else {
        fprintf(stderr, "error: %s\n", err ? err : "error");
    }
    return 2;
}

static void wait_until_retry(live_ctx *ctx, gd_control_server *control,
                             const gd_control_ops *ops,
                             const gd_tap_retry_state *retry, uint64_t end) {
    for (int i = 0; i < 40; i++) { // at most ~2s with 50ms steps
        if (ctx->quit) return;
        uint64_t now = now_usec();
        if (end && now >= end) return;
        if (gd_tap_retry_due(retry, now)) return;
        if (control && ops) (void)gd_control_server_poll(control, ops);
        usleep(50000);
    }
}

int gd_worker_live_run(const gd_worker_opts *o) {
    gd_active_engine engine;
    gd_active_runtime rt;
    gd_audit_log audit;
    memset(&audit, 0, sizeof(audit));
    audit.fd = -1;
    gd_bridge_client bridge;
    gd_bridge_client_init(&bridge);
    gd_active_taps *taps = NULL;
    gd_control_server *control = NULL;
    gd_bridge_sink sink;
    memset(&sink, 0, sizeof(sink));

    if (gd_bridge_client_open(&bridge, o->manifest, o->endpoint_file,
                              o->token_file, o->allow_same_uid) != 0) {
        return fail(o, bridge.detail[0] ? bridge.detail
                                        : "bridge_open_or_auth_failed");
    }
    SDBridgeReply rep;
    memset(&rep, 0, sizeof(rep));
    if (gd_bridge_client_status(&bridge, &rep) != 0) {
        gd_bridge_client_close(&bridge);
        return fail(o, "bridge_status_failed");
    }
    int bridge_ok = gd_bridge_client_ready(&bridge);

    char err[192] = "";
    if (gd_worker_setup_engine(o, &engine, &rt, NULL, 0, err, sizeof(err)) !=
        0) {
        gd_bridge_client_close(&bridge);
        return fail(o, err[0] ? err : "engine_setup_failed");
    }
    char audit_path[512] = "";
    if (!o->no_audit) {
        if (o->audit_path) {
            snprintf(audit_path, sizeof(audit_path), "%s", o->audit_path);
        } else {
            gd_worker_default_audit_path(audit_path, sizeof(audit_path),
                                         (int)geteuid());
        }
        // Live relay requires an owner-only audit log; fail closed rather than
        // running un-audited if the path is missing, unsafe or unwritable.
        if (audit_path[0] == '\0' ||
            gd_audit_open(&audit, audit_path, o->audit_max_bytes) != 0) {
            gd_bridge_client_close(&bridge);
            return fail(o, "audit_open_failed");
        }
        rt.audit = &audit;
    }
    gd_active_runtime_read_screen(&rt);
    snprintf(rt.tag, sizeof(rt.tag), "%s", "live");
    gd_active_set_prereqs(&engine, rt.screen_capture_access, rt.post_access);
    gd_active_set_backend_ready(&engine, bridge_ok ? 1 : 0);
    gd_bridge_sink_for_client(&sink, &bridge);
    double cx = 0, cy = 0;
    if (gd_bridge_client_cursor_pos(&bridge, &cx, &cy) == 0) {
        gd_active_set_cursor(&engine, cx, cy, 1);
    }

    char control_path[256];
    if (o->control_socket) {
        snprintf(control_path, sizeof(control_path), "%s", o->control_socket);
    } else {
        gd_control_path_default(control_path, sizeof(control_path),
                                (int)geteuid());
    }

    live_ctx ctx;
    memset(&ctx, 0, sizeof(ctx));
    ctx.o = o;
    ctx.engine = &engine;
    ctx.sink = &sink;
    ctx.rt = &rt;
    ctx.bridge = &bridge;
    ctx.audit = rt.audit;
    ctx.taps = NULL;
    ctx.control_path = control_path;
    ctx.quit = 0;
    gd_worker_policy_init(&ctx.policy, o->require_confirmation, o->high_risk);
    engine.safety.require_confirmation = o->require_confirmation ? 1 : 0;
    gd_active_set_safety_query(&engine, gd_worker_live_safety_query, &ctx);
    gd_control_ops ops;
    gd_worker_control_ops_init(&ops, &ctx);

    if (!o->no_control) {
        char cerr[128] = "";
        if (gd_control_server_open(&control, control_path, cerr,
                                   sizeof(cerr)) != 0) {
            gd_bridge_client_close(&bridge);
            if (rt.audit) gd_audit_close(&audit);
            return fail(o, cerr[0] ? cerr : "control_server_failed");
        }
    }

    uint64_t start = now_usec();
    uint64_t end = o->duration_ms > 0
                       ? start + (uint64_t)o->duration_ms * 1000ULL
                       : 0;
    gd_tap_retry_state retry;
    gd_tap_retry_init(&retry);
    int exit_code = 0;
    snprintf(ctx.detail, sizeof(ctx.detail), "%s",
             bridge_ok ? "starting" : "bridge_not_ready");

    for (;;) {
        if (ctx.quit) break;
        uint64_t now = now_usec();
        if (end && now >= end) break;
        if (o->no_taps) {
            // Diagnostics/tests: serve control commands and audit without
            // creating any event taps or touching input.
            snprintf(ctx.detail, sizeof(ctx.detail), "control_only_no_taps");
            gd_active_runtime_refresh(&rt, now, 1);
            if (control) (void)gd_control_server_poll(control, &ops);
            gd_active_tick(&engine, &sink, now);
            if (o->once) break;
            usleep(20000);
            continue;
        }
        gd_active_runtime_refresh(&rt, now, 1);
        int prereqs = rt.listen_access && rt.post_access &&
                      rt.screen_capture_access && engine.backend_ready;
        if (!prereqs) {
            snprintf(ctx.detail, sizeof(ctx.detail),
                     "prereqs_not_ready(listen=%d,post=%d,screen=%d,backend=%d)",
                     rt.listen_access, rt.post_access,
                     rt.screen_capture_access, engine.backend_ready);
            if (o->once) {
                exit_code = 2;
                break;
            }
            if (!gd_tap_retry_due(&retry, now)) {
                wait_until_retry(&ctx, control, &ops, &retry, end);
            }
            gd_tap_retry_failed(&retry, now);
            wait_until_retry(&ctx, control, &ops, &retry, end);
            continue;
        }
        if (!taps) {
            char terr[192] = "";
            unsigned mask = 0;
            if (gd_active_taps_create(&engine, &rt, &sink, &taps, &mask, terr,
                                      sizeof(terr)) != 0) {
                snprintf(ctx.detail, sizeof(ctx.detail), "tap_create_failed:%s",
                         terr);
                gd_degraded_inc(&engine.degraded,
                                GD_DEGRADED_TAP_NOT_LISTENING);
                gd_tap_retry_failed(&retry, now);
                if (o->once) {
                    exit_code = 2;
                    break;
                }
                wait_until_retry(&ctx, control, &ops, &retry, end);
                continue;
            }
            gd_tap_retry_succeeded(&retry);
            ctx.taps = taps;
            snprintf(ctx.detail, sizeof(ctx.detail), "running");
        }
        int run_ms = 0;
        if (end) {
            uint64_t rem = end > now ? (end - now) / 1000 : 0;
            run_ms = rem > 0 ? (int)rem : 1;
        }
        char rerr[192] = "";
        gd_active_taps_run(taps, run_ms, o->once, control, &ops, &ctx.quit,
                           rerr, sizeof(rerr));
        if (o->once) {
            exit_code = gd_active_taps_complete(taps) ? 0 : 2;
        }
        break;
    }

    unsigned tap_mask = taps ? gd_active_taps_created_mask(taps) : 0;
    int tap_rebuilds = taps ? gd_active_taps_rebuilds(taps) : 0;
    uint64_t tap_disabled = taps ? gd_active_taps_disabled_count(taps) : 0;
    int tap_ready = taps ? gd_active_taps_complete(taps) : 0;
    if (taps) {
        gd_active_taps_stop(taps);
        gd_active_taps_destroy(taps);
        ctx.taps = NULL;
    }
    gd_active_exit_reset(&engine, &sink);

    gd_status_snapshot final_snap;
    gd_worker_fill_status(&final_snap, o, &rt, &bridge, rt.audit, NULL,
                          control_path, "run", ctx.detail);
    final_snap.taps_created_mask = tap_mask;
    final_snap.taps_ready = tap_ready;
    final_snap.rebuilds = tap_rebuilds;
    final_snap.disabled_count = tap_disabled;
    final_snap.bridge_ready = gd_bridge_client_ready(&bridge);
    final_snap.safety_require_confirmation =
        ctx.policy.require_confirmation ? 1 : 0;
    final_snap.safety_high_risk = ctx.policy.high_risk ? 1 : 0;
    uint64_t final_now = now_usec();
    final_snap.safety_confirmation_pending =
        gd_worker_policy_confirmation_pending(&ctx.policy, final_now);
    final_snap.safety_confirmation_remaining_ms =
        gd_worker_policy_confirmation_remaining_ms(&ctx.policy, final_now);
    if (final_snap.audit_path[0] == '\0' && audit_path[0]) {
        snprintf(final_snap.audit_path, sizeof(final_snap.audit_path), "%s",
                 audit_path);
    }

    if (o->json) {
        fputs("{\"schema\":\"goldendive.input-relay.run.v1\",\"ok\":",
              stdout);
        fputs(exit_code == 0 ? "true" : "false", stdout);
        fputs(",\"status\":", stdout);
        gd_status_write_json(stdout, &final_snap, &engine);
        fputs("}\n", stdout);
    } else {
        printf("macos-input-relay-worker run: %s\n", ctx.detail);
        printf("taps: mask=0x%x ready=%d rebuilds=%d disabled=%llu\n", tap_mask,
               tap_ready, tap_rebuilds,
               (unsigned long long)tap_disabled);
        printf("counters: events=%llu relayed=%llu passed=%llu resets=%llu\n",
               (unsigned long long)engine.counters.events,
               (unsigned long long)engine.counters.relayed,
               (unsigned long long)engine.counters.passed,
               (unsigned long long)engine.counters.resets);
    }

    if (control) gd_control_server_close(control);
    if (rt.audit) gd_audit_close(&audit);
    gd_bridge_client_close(&bridge);
    return exit_code;
}
