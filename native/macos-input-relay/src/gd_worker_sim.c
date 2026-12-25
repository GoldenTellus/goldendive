// SPDX-License-Identifier: MIT
// gd_worker_sim.c — --dry-run/--mock-bridge and one-shot --simulate mode.
//
// Dry/mock mode never opens the bridge, never creates taps and never touches
// OS input. Non-dry --simulate requires --allow-simulate-inject and emits
// reports through the real (usually mock socket) bridge so AUTH/STATUS/
// KEYBOARD/POINTING/RESET can be integration-tested.

#include "gd_worker.h"

#include <stdio.h>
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

static void print_sink_reports_text(const gd_dry_sink *d) {
    for (int i = 0; i < d->count; i++) {
        const gd_dry_report *r = &d->reports[i];
        if (r->kind == GD_DRY_KIND_RESET) {
            puts("report reset");
        } else if (r->kind == GD_DRY_KIND_KEYBOARD) {
            printf("report keyboard modifiers=%u keys=%u,%u,%u,%u,%u,%u\n",
                   (unsigned)r->modifiers, (unsigned)r->keys6[0],
                   (unsigned)r->keys6[1], (unsigned)r->keys6[2],
                   (unsigned)r->keys6[3], (unsigned)r->keys6[4],
                   (unsigned)r->keys6[5]);
        } else if (r->kind == GD_DRY_KIND_POINTING) {
            printf("report pointing buttons=%u dx=%d dy=%d wy=%d wx=%d\n",
                   (unsigned)r->buttons, (int)r->dx, (int)r->dy,
                   (int)r->wheel_y, (int)r->wheel_x);
        } else if (r->kind == GD_DRY_KIND_WARP) {
            printf("report warp x=%.2f y=%.2f\n", r->x, r->y);
        }
    }
}

int gd_worker_run_sim(const gd_worker_opts *o) {
    int dry = o->dry_run || o->mock_bridge;
    if (!dry && o->simulate_count > 0 && !o->allow_simulate_inject) {
        return fail(o, "simulate_inject_requires_allow_simulate_inject");
    }
    gd_active_engine engine;
    gd_active_runtime rt;
    gd_audit_log audit;
    memset(&audit, 0, sizeof(audit));
    audit.fd = -1;
    gd_bridge_client bridge;
    gd_bridge_client_init(&bridge);
    gd_dry_sink dry_sink;
    memset(&dry_sink, 0, sizeof(dry_sink));
    gd_bridge_sink sink;
    memset(&sink, 0, sizeof(sink));

    char err[192] = "";
    int audit_on = 0;
    if (o->audit_path && !o->no_audit) {
        if (gd_audit_open(&audit, o->audit_path, o->audit_max_bytes) != 0) {
            return fail(o, "audit_open_failed");
        }
        audit_on = 1;
    }
    if (gd_worker_setup_engine(o, &engine, &rt, audit_on ? &audit : NULL, 1,
                               err, sizeof(err)) != 0) {
        if (audit_on) gd_audit_close(&audit);
        return fail(o, err[0] ? err : "engine_setup_failed");
    }
    gd_active_runtime_read_screen(&rt);
    snprintf(rt.tag, sizeof(rt.tag), "%s", "simulate");

    if (dry) {
        double cx = o->cursor_xy_set ? o->cursor_x : 0.0;
        double cy = o->cursor_xy_set ? o->cursor_y : 0.0;
        gd_dry_sink_init(&dry_sink, cx, cy);
        gd_dry_sink_bind(&sink, &dry_sink);
        if (!o->cursor_xy_set) gd_active_set_cursor(&engine, cx, cy, 0);
    } else {
        if (gd_bridge_client_open(&bridge, o->manifest, o->endpoint_file,
                                  o->token_file, o->allow_same_uid) != 0) {
            if (audit_on) gd_audit_close(&audit);
            return fail(o, bridge.detail[0] ? bridge.detail
                                            : "bridge_open_or_auth_failed");
        }
        SDBridgeReply rep;
        memset(&rep, 0, sizeof(rep));
        if (gd_bridge_client_status(&bridge, &rep) != 0) {
            gd_bridge_client_close(&bridge);
            if (audit_on) gd_audit_close(&audit);
            return fail(o, "bridge_status_failed");
        }
        if (!gd_bridge_client_ready(&bridge)) {
            gd_bridge_client_close(&bridge);
            if (audit_on) gd_audit_close(&audit);
            return fail(o, "bridge_not_ready");
        }
        gd_bridge_sink_for_client(&sink, &bridge);
        gd_active_set_backend_ready(&engine, 1);
        double cx = 0, cy = 0;
        if (o->cursor_xy_set) {
            cx = o->cursor_x;
            cy = o->cursor_y;
        } else if (gd_bridge_client_cursor_pos(&bridge, &cx, &cy) != 0) {
            cx = cy = 0;
        }
        gd_active_set_cursor(&engine, cx, cy, 1);
    }

    uint64_t base = o->event_time_usec ? o->event_time_usec : now_usec();
    char *rbuf = NULL;
    size_t rlen = 0;
    FILE *rmem = NULL;
    if (o->json) rmem = open_memstream(&rbuf, &rlen);

    int results = 0;
    for (int i = 0; i < o->simulate_count; i++) {
        gd_active_event ev;
        uint64_t ts = base + (uint64_t)i * 20000ULL;
        char perr[128] = "";
        if (gd_worker_parse_event(o->simulates[i], ts, &ev, perr,
                                  sizeof(perr)) != 0) {
            if (rmem) fclose(rmem);
            free(rbuf);
            if (!dry) gd_bridge_client_close(&bridge);
            if (audit_on) gd_audit_close(&audit);
            return fail(o, perr[0] ? perr : "bad_simulate_spec");
        }
        gd_active_result res;
        gd_active_runtime_process(&rt, &ev, &sink, &res, ev.timestamp_usec);
        if (o->json && rmem) {
            if (results) fputc(',', rmem);
            gd_worker_write_result_json(rmem, &ev, &res);
        } else if (!o->json) {
            printf("event type=%s tap=%d decision=%s reason=%s consumed=%d\n",
                   gd_event_type_name(ev.type), ev.tap_id,
                   gd_decision_name(res.decision),
                   gd_shape_reason_name(res.reason), res.consumed);
        }
        results++;
    }

    if (!dry) {
        gd_active_exit_reset(&engine, &sink);
    }
    gd_status_snapshot snap;
    gd_worker_fill_status(&snap, o, &rt, &bridge,
                          audit_on ? &audit : NULL, NULL, NULL,
                          dry ? (o->mock_bridge ? "mock" : "dry_run")
                              : "simulate",
                          "ok");
    if (o->json) {
        if (rmem) fclose(rmem);
        fputs("{\"schema\":\"goldendive.input-relay.run.v1\",\"ok\":true,"
              "\"results\":[",
              stdout);
        if (rbuf) fputs(rbuf, stdout);
        fputs("],\"reports\":", stdout);
        gd_dry_sink_write_json(stdout, &dry_sink);
        fputs(",\"status\":", stdout);
        gd_status_write_json(stdout, &snap, &engine);
        fputs("}\n", stdout);
    } else if (dry) {
        print_sink_reports_text(&dry_sink);
    }
    free(rbuf);
    if (!dry) gd_bridge_client_close(&bridge);
    if (audit_on) gd_audit_close(&audit);
    return 0;
}
