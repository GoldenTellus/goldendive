// SPDX-License-Identifier: MIT
// gd_worker_status.c — `macos-input-relay-worker --status`.

#include "gd_worker.h"

#include <stdio.h>
#include <string.h>
#include <unistd.h>

static void print_error(const gd_worker_opts *o, const char *err) {
    if (o->json) {
        printf("{\"schema\":\"goldendive.input-relay.status.v1\",\"ok\":false,"
               "\"error\":\"%s\"}\n",
               err ? err : "error");
    } else {
        fprintf(stderr, "error: %s\n", err ? err : "error");
    }
}

int gd_worker_status(const gd_worker_opts *o) {
    gd_active_engine engine;
    gd_active_runtime rt;
    gd_bridge_client bridge;
    gd_bridge_client_init(&bridge);
    char err[192] = "";
    if (gd_worker_setup_engine(o, &engine, &rt, NULL, 0, err, sizeof(err)) != 0) {
        print_error(o, err[0] ? err : "engine_setup_failed");
        return 2;
    }
    gd_active_runtime_read_screen(&rt);
    gd_active_set_prereqs(&engine, rt.screen_capture_access, rt.post_access);

    if (!o->dry_run && !o->mock_bridge) {
        if (gd_bridge_client_open(&bridge, o->manifest, o->endpoint_file,
                                  o->token_file, o->allow_same_uid) == 0) {
            SDBridgeReply rep;
            memset(&rep, 0, sizeof(rep));
            (void)gd_bridge_client_status(&bridge, &rep);
        }
    }

    char control_path[256];
    if (o->control_socket) {
        snprintf(control_path, sizeof(control_path), "%s", o->control_socket);
    } else {
        gd_control_path_default(control_path, sizeof(control_path),
                                (int)geteuid());
    }
    gd_bridge_sink sink;
    memset(&sink, 0, sizeof(sink));
    (void)sink;

    if (!o->dry_run && !o->mock_bridge && !o->no_control &&
        access(control_path, F_OK) == 0) {
        char resp[GD_CONTROL_RESP_MAX];
        if (gd_control_request(control_path, "{\"cmd\":\"status\"}", resp,
                               sizeof(resp)) == 0 &&
            resp[0] == '{') {
            printf("%s\n", resp);
            gd_bridge_client_close(&bridge);
            return 0;
        }
    }

    int bridge_ok = gd_bridge_client_ready(&bridge);
    const char *detail = bridge_ok ? "ok" : (bridge.detail[0] ? bridge.detail
                                                             : "bridge_unavailable");
    gd_status_snapshot snap;
    gd_worker_fill_status(&snap, o, &rt, &bridge, NULL, NULL, control_path,
                          "status", detail);
    snap.bridge_ready = bridge_ok;
    if (o->json) {
        gd_status_write_json(stdout, &snap, &engine);
        fputc('\n', stdout);
    } else {
        printf("macos-input-relay-worker status\n");
        printf("preflight: listen=%d post=%d screen=%d ax=%d\n",
               rt.listen_access, rt.post_access, rt.screen_capture_access,
               rt.ax_trusted);
        printf("bridge: kind=%s ready=%d detail=%s\n", snap.bridge_kind,
               snap.bridge_ready, snap.bridge_detail);
        printf("safety: enabled=%d fail_closed=%d require_confirmation=%d "
               "high_risk=%d\n", engine.safety.enabled,
               engine.safety.fail_closed,
               engine.safety.require_confirmation, o->high_risk);
        printf("control: %s\n", control_path);
    }
    gd_bridge_client_close(&bridge);
    return 0;
}
