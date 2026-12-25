// SPDX-License-Identifier: MIT
// gd_cursor.c — Closed-loop cursor convergence (pure logic, no CoreGraphics).

#include "gd_cursor.h"

#include <math.h>
#include <string.h>

void gd_cursor_init(gd_cursor_state *c) {
    if (!c) return;
    memset(c, 0, sizeof(*c));
    c->max_steps = GD_CURSOR_MAX_STEPS;
}

void gd_cursor_cancel(gd_cursor_state *c) {
    if (!c) return;
    c->active = 0;
}

void gd_cursor_begin(gd_cursor_state *c, double cur_x, double cur_y,
                     double target_x, double target_y, uint64_t now_usec) {
    if (!c) return;
    c->pos_x = cur_x;
    c->pos_y = cur_y;
    c->target_x = target_x;
    c->target_y = target_y;
    c->steps = 0;
    c->warps = 0;
    c->converged = 0;
    c->active = 1;
    if (c->max_steps <= 0) c->max_steps = GD_CURSOR_MAX_STEPS;
    // Allow the first step immediately while keeping later pacing at 8ms.
    c->last_step_usec = now_usec >= GD_CURSOR_STEP_INTERVAL_USEC
                            ? now_usec - GD_CURSOR_STEP_INTERVAL_USEC
                            : 0;
}

static int steps_needed(double cur_x, double cur_y, double target_x,
                        double target_y) {
    double dx = fabs(target_x - cur_x);
    double dy = fabs(target_y - cur_y);
    double max_axis = dx > dy ? dx : dy;
    return (int)ceil(max_axis / (double)GD_CURSOR_CHUNK_MAX_PX);
}

int gd_cursor_needs_warp(const gd_cursor_state *c, double cur_x, double cur_y) {
    if (!c) return 0;
    double dx = fabs(c->target_x - cur_x);
    double dy = fabs(c->target_y - cur_y);
    if (dx <= GD_CURSOR_TOLERANCE_PX && dy <= GD_CURSOR_TOLERANCE_PX) return 0;
    if (dx > GD_CURSOR_WARP_FALLBACK_PX || dy > GD_CURSOR_WARP_FALLBACK_PX) {
        return 1;
    }
    return steps_needed(cur_x, cur_y, c->target_x, c->target_y) > c->max_steps;
}

static int8_t axis_delta(double residual) {
    double a = fabs(residual);
    if (a < 0.5) return 0;
    double mag;
    if (a <= 4.0) {
        mag = GD_CURSOR_MICRO_STEP_PX;
    } else if (a <= 8.0) {
        mag = GD_CURSOR_CHUNK_MIN_PX;
    } else {
        mag = a < GD_CURSOR_CHUNK_MAX_PX ? a : GD_CURSOR_CHUNK_MAX_PX;
    }
    if (mag > 127.0) mag = 127.0;
    double signed_v = residual > 0 ? mag : -mag;
    return (int8_t)lround(signed_v);
}

gd_cursor_status gd_cursor_step(gd_cursor_state *c, double actual_x,
                                double actual_y, uint64_t now_usec,
                                int8_t *out_dx, int8_t *out_dy,
                                double *out_warp_x, double *out_warp_y) {
    if (out_dx) *out_dx = 0;
    if (out_dy) *out_dy = 0;
    if (out_warp_x) *out_warp_x = 0;
    if (out_warp_y) *out_warp_y = 0;
    if (!c || !c->active) return GD_CURSOR_DONE;

    c->pos_x = actual_x;
    c->pos_y = actual_y;
    double rx = c->target_x - actual_x;
    double ry = c->target_y - actual_y;
    if (fabs(rx) <= GD_CURSOR_TOLERANCE_PX &&
        fabs(ry) <= GD_CURSOR_TOLERANCE_PX) {
        c->converged = 1;
        c->active = 0;
        return GD_CURSOR_DONE;
    }
    if (c->steps >= c->max_steps || gd_cursor_needs_warp(c, actual_x, actual_y)) {
        c->warps++;
        c->active = 0;
        if (out_warp_x) *out_warp_x = c->target_x;
        if (out_warp_y) *out_warp_y = c->target_y;
        return GD_CURSOR_WARP;
    }
    if (c->steps > 0 &&
        now_usec < c->last_step_usec + GD_CURSOR_STEP_INTERVAL_USEC) {
        return GD_CURSOR_WAIT;
    }
    int8_t dx = axis_delta(rx);
    int8_t dy = axis_delta(ry);
    if (dx == 0 && dy == 0) {
        c->converged = 1;
        c->active = 0;
        return GD_CURSOR_DONE;
    }
    c->steps++;
    c->last_step_usec = now_usec;
    c->pos_x = actual_x + (double)dx;
    c->pos_y = actual_y + (double)dy;
    if (out_dx) *out_dx = dx;
    if (out_dy) *out_dy = dy;
    return GD_CURSOR_STEP;
}
