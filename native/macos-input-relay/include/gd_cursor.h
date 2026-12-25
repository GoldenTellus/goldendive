// SPDX-License-Identifier: MIT
// gd_cursor.h — Closed-loop cursor convergence with 1px micro-step and warp
// fallback (design notes in docs/scope.md C-08 / SKY-06 / SKY-17).
//
// Pure state machine: the caller polls the real cursor position and forwards
// each selected step to the VHID pointing endpoint. Step pacing is 8ms
// (~125Hz) so cursor convergence stays below the 200Hz physical hot-path
// ceiling (5000us); a single report never exceeds 28px and shrinks to 2px and
// then 1px micro-steps near the target. Far targets or >40 steps fall back to
// a single warp when the caller permits it.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_CURSOR_H
#define GD_CURSOR_H

#include <stdint.h>

#define GD_CURSOR_MICRO_STEP_PX      1
#define GD_CURSOR_CHUNK_MIN_PX       2
#define GD_CURSOR_CHUNK_MAX_PX       28
#define GD_CURSOR_MAX_STEPS          40
#define GD_CURSOR_TOLERANCE_PX       0.5
#define GD_CURSOR_STEP_INTERVAL_USEC 8000ULL
#define GD_CURSOR_HOTPATH_MIN_USEC   5000ULL  // 200Hz ceiling
#define GD_CURSOR_WARP_FALLBACK_PX   768.0

typedef enum {
    GD_CURSOR_DONE = 0,
    GD_CURSOR_STEP = 1,
    GD_CURSOR_WARP = 2,
    GD_CURSOR_WAIT = 3, // pacing budget not elapsed yet
} gd_cursor_status;

typedef struct {
    double target_x;
    double target_y;
    double pos_x;
    double pos_y;
    int steps;
    int max_steps;
    uint64_t last_step_usec;
    int active;
    int converged;
    int warps;
} gd_cursor_state;

void gd_cursor_init(gd_cursor_state *c);
void gd_cursor_begin(gd_cursor_state *c, double cur_x, double cur_y,
                     double target_x, double target_y, uint64_t now_usec);
void gd_cursor_cancel(gd_cursor_state *c);

// Pure planning: would the target need a warp fallback (far or >max_steps)?
int gd_cursor_needs_warp(const gd_cursor_state *c, double cur_x, double cur_y);

// Advance the closed loop. `actual_x/actual_y` is the freshly polled cursor
// position. On GD_CURSOR_STEP, out_dx/out_dy hold the relative VHID delta.
// On GD_CURSOR_WARP, out_warp_x/out_warp_y hold the warp destination.
gd_cursor_status gd_cursor_step(gd_cursor_state *c, double actual_x,
                                double actual_y, uint64_t now_usec,
                                int8_t *out_dx, int8_t *out_dy,
                                double *out_warp_x, double *out_warp_y);

#endif // GD_CURSOR_H
