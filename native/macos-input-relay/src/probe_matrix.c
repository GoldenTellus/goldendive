// SPDX-License-Identifier: MIT
// probe_matrix.c — `macos-input-probe matrix` command.

#include "probe_matrix.h"
#include "gd_event_tap.h"

#include <stdlib.h>
#include <string.h>
#include <time.h>

int probe_cmd_matrix(int argc, char **argv) {
    matrix_ctx *ctx = (matrix_ctx *)calloc(1, sizeof(*ctx));
    if (!ctx) return 1;
    gd_degraded_init(&ctx->degraded);
    ctx->generated_at = (uint64_t)time(NULL);
    ctx->execute = probe_flag(argc, argv, "--execute") ? 1 : 0;
    ctx->allow_global = probe_flag(argc, argv, "--allow-global") ? 1 : 0;
    ctx->allow_vhid = probe_flag(argc, argv, "--allow-vhid") ? 1 : 0;
    ctx->allow_skylight = probe_flag(argc, argv, "--allow-skylight") ? 1 : 0;
    ctx->spawn_target = probe_flag(argc, argv, "--spawn-target") ? 1 : 0;
    ctx->activate_target = probe_flag(argc, argv, "--activate-target") ? 1 : 0;
    ctx->target_pid = (int)probe_arg_ll(argc, argv, "--target-pid", 0);
    ctx->listen_access = gd_listen_access_preflight();
    ctx->post_access = gd_post_access_preflight();

    probe_opts opts;
    probe_opts_from_args(argc, argv, &opts);
    if (probe_bridge_status_query(&opts, &ctx->bridge) != 0 ||
        !ctx->bridge.connected) {
        gd_degraded_inc(&ctx->degraded, GD_DEGRADED_BACKEND_OFFLINE);
    }
    ctx->vhid_mouse_dev_id = ctx->bridge.vhid_mouse_dev_id;
    ctx->vhid_kbd_dev_id = ctx->bridge.vhid_kbd_dev_id;
    ctx->vhid_mouse_dev_known = ctx->vhid_mouse_dev_id != 0;
    ctx->vhid_kbd_dev_known = ctx->vhid_kbd_dev_id != 0;

    matrix_build_offline(ctx);
    matrix_build_security(ctx);
    if (ctx->execute) {
        matrix_execute(ctx);
    }
    if (!ctx->execute) {
        matrix_row *t8 = matrix_find_row(ctx, "T8.disabled_revoked_uninstall");
        if (t8) {
            row_note(t8, "offline matrix: run with --execute for live visibility rows");
        }
    }

    matrix_print_json(stdout, ctx);
    fflush(stdout);

    int failed = 0;
    for (int i = 0; i < ctx->count; i++) {
        if (strcmp(ctx->rows[i].status, "fail") == 0) failed++;
    }
    free(ctx);
    return failed ? 1 : 0;
}
