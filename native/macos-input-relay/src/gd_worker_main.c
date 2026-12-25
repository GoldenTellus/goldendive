// SPDX-License-Identifier: MIT
// gd_worker_main.c — macos-input-relay-worker entry point.

#include "gd_worker.h"
#include "gd_worker_entry.h"

#include <stdio.h>

int gd_worker_run(const gd_worker_opts *o) {
    if (!o) return 2;
    if (o->dry_run || o->mock_bridge || o->simulate_count > 0) {
        return gd_worker_run_sim(o);
    }
    return gd_worker_live_run(o);
}

int gd_worker_entry_main(int argc, char **argv) {
    gd_worker_opts o;
    char err[192] = "";
    if (gd_worker_parse_args(argc, argv, &o, err, sizeof(err)) != 0) {
        if (o.json) {
            printf("{\"schema\":\"goldendive.input-relay.status.v1\","
                   "\"ok\":false,\"error\":\"%s\"}\n",
                   err[0] ? err : "bad_args");
        } else {
            fprintf(stderr, "error: %s\n", err[0] ? err : "bad_args");
        }
        return 2;
    }
    if (o.status_mode == 2) {
        gd_worker_usage();
        return 0;
    }
    if (o.status_mode) return gd_worker_status(&o);
    return gd_worker_run(&o);
}

#ifndef GD_WORKER_NO_MAIN
int main(int argc, char **argv) {
    return gd_worker_entry_main(argc, argv);
}
#endif
