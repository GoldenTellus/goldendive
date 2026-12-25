// SPDX-License-Identifier: MIT
// gd_active_internal.h — internal helpers shared by gd_active*.c modules.

#ifndef GD_ACTIVE_INTERNAL_H
#define GD_ACTIVE_INTERNAL_H

#include "gd_active.h"

gd_event_fields gd_active_fields_from_event(const gd_active_event *ev);
int gd_active_apply_passthrough(gd_active_engine *e, const gd_active_event *ev,
                                uint64_t now_usec, gd_active_result *r);
void gd_active_register_reason_counter(gd_active_engine *e,
                                       gd_shape_reason reason);
void gd_active_finish_result(gd_active_engine *e, gd_active_result *r,
                             gd_active_result *out);

void gd_active_reset_local_state(gd_active_engine *e);
void gd_active_on_backend_failure(gd_active_engine *e, uint64_t now_usec);
void gd_active_ensure_tunnel(gd_active_engine *e, uint64_t now_usec);
int gd_active_emit_move(gd_active_engine *e, const gd_bridge_sink *sink,
                        double tx, double ty, uint64_t now_usec);
int gd_active_advance_cursor(gd_active_engine *e, const gd_bridge_sink *sink,
                             uint64_t now_usec);
int gd_active_enqueue_relay(gd_active_engine *e, const gd_active_event *ev,
                            uint64_t now_usec, const gd_bridge_sink *sink,
                            gd_active_result *out);

#endif // GD_ACTIVE_INTERNAL_H
