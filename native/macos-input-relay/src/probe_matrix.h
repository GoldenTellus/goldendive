// SPDX-License-Identifier: MIT
// probe_matrix.h — T1–T8 visibility matrix row model and JSON output.

#ifndef GD_PROBE_MATRIX_H
#define GD_PROBE_MATRIX_H

#include "probe_common.h"
#include "gd_degraded.h"
#include "gd_event_tap.h"
#include "gd_input_filter.h"

#include <stdio.h>

#define MATRIX_MAX_ROWS 64
#define MATRIX_MAX_NOTES 6

typedef struct {
    char id[40];
    char scenario[96];
    char path[48];
    char status[24];
    int has_expected;
    gd_decision expected_decision;
    gd_shape_reason expected_reason;
    int has_offline;
    gd_decision offline_decision;
    gd_shape_reason offline_reason;
    int offline_ok;
    int has_offline_expectation;
    int observed_count;
    unsigned visible_tap_mask;
    int has_observed_fields;
    gd_listen_event observed;
    int has_degraded;
    gd_degraded_reason degraded;
    char notes[MATRIX_MAX_NOTES][160];
    int note_count;
} matrix_row;

typedef struct {
    matrix_row rows[MATRIX_MAX_ROWS];
    int count;
    gd_degraded_state degraded;
    probe_bridge_status bridge;
    int listen_access;
    int post_access;
    int listen_created_mask;
    int execute;
    int allow_global;
    int allow_vhid;
    int allow_skylight;
    int spawn_target;
    int activate_target;
    int target_pid;
    uint32_t target_window_id;
    double target_cx;
    double target_cy;
    double target_x, target_y, target_w, target_h;
    int frontmost_pid;
    int vhid_mouse_dev_known;
    int vhid_kbd_dev_known;
    int64_t vhid_mouse_dev_id;
    int64_t vhid_kbd_dev_id;
    char target_log[512];
    pid_t target_child;
    uint64_t generated_at;
    void *exec;
} matrix_ctx;

matrix_row *matrix_add_row(matrix_ctx *ctx, const char *id,
                           const char *scenario, const char *path);
matrix_row *matrix_find_row(matrix_ctx *ctx, const char *id);
void row_note(matrix_row *row, const char *fmt, ...)
    __attribute__((format(printf, 2, 3)));
void row_set_expected(matrix_row *row, gd_decision decision,
                      gd_shape_reason reason);
void row_set_offline(matrix_row *row, const gd_event_fields *ev,
                     const gd_classify_ctx *cctx);
void row_set_status(matrix_row *row, const char *status);
void row_set_degraded(matrix_ctx *ctx, matrix_row *row,
                      gd_degraded_reason reason);
void row_set_observed(matrix_row *row, const gd_listen_event *obs,
                      int count, unsigned tap_mask);

void matrix_build_offline(matrix_ctx *ctx);
void matrix_build_security(matrix_ctx *ctx);
int matrix_execute(matrix_ctx *ctx);
void matrix_print_json(FILE *out, const matrix_ctx *ctx);

#endif // GD_PROBE_MATRIX_H
