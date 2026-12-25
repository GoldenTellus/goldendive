// SPDX-License-Identifier: MIT
// gd_active_taps.h — Active 5-tap HID/Session/Annotated consume/relay engine.
//
// Registers five filter taps (HID head, Session head/tail, Annotated
// head/tail), tracks own listen-only taps so probe/voice/pointer monitors never
// trigger a reseat, applies foreign-tap reseat limiting (100ms / 2s burst 8 /
// 2s backoff), 1s incomplete-set retry, generation guards for retired taps and
// 5s/1s health intervals. Events are classified by the active engine via the
// runtime; resume/relay decisions consume, passthrough decisions are returned
// normalized or untouched.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_ACTIVE_TAPS_H
#define GD_ACTIVE_TAPS_H

#include "gd_active.h"
#include "gd_runtime.h"

#include <stddef.h>
#include <stdint.h>

typedef struct gd_active_taps gd_active_taps;

int gd_active_taps_create(gd_active_engine *engine, gd_active_runtime *rt,
                          const gd_bridge_sink *sink, gd_active_taps **out,
                          unsigned *created_mask, char *err, size_t errcap);
void gd_active_taps_destroy(gd_active_taps *taps);
int gd_active_taps_rebuild(gd_active_taps *taps);
int gd_active_taps_check_order(gd_active_taps *taps, uint64_t now_usec);

// Run the active loop. duration_ms=0 until stop; once=1 executes a single
// health/tick/control cycle then returns. external_stop may be NULL.
int gd_active_taps_run(gd_active_taps *taps, int duration_ms, int once,
                       gd_control_server *control,
                       const gd_control_ops *control_ops,
                       volatile int *external_stop, char *err, size_t errcap);
void gd_active_taps_stop(gd_active_taps *taps);
void gd_active_taps_request_stop(void);

unsigned gd_active_taps_created_mask(const gd_active_taps *taps);
uint64_t gd_active_taps_disabled_count(const gd_active_taps *taps);
int gd_active_taps_rebuilds(const gd_active_taps *taps);
uint64_t gd_active_taps_generation(const gd_active_taps *taps);
int gd_active_taps_complete(const gd_active_taps *taps);
uint64_t gd_active_taps_reseat_denied(const gd_active_taps *taps);

#endif // GD_ACTIVE_TAPS_H
