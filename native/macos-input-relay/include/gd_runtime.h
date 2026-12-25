// SPDX-License-Identifier: MIT
// gd_runtime.h — Runtime glue between CGEvent taps and the active engine.
//
// Supplies sender identity/IME classification, foreground window context,
// VHID registry IDs, SafetyGate input (metadata only, no AXValue), audit
// logging and bounded context refresh for the active 5-tap worker.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_RUNTIME_H
#define GD_RUNTIME_H

#include "gd_active.h"
#include "gd_audit.h"
#include "gd_control.h"
#include "gd_event_extract.h"
#include "gd_ime_cache.h"

#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>

typedef struct {
    gd_active_engine *engine;
    gd_audit_log *audit;
    gd_ime_cache ime_cache;
    int simulate_mode;
    gd_safety_input sim_safety;

    int listen_access;
    int post_access;
    int screen_capture_access;
    int ax_trusted;
    int macos_major;
    int macos_minor;
    uint64_t last_context_usec;
    uint64_t audit_seq;
    char tag[24];
} gd_active_runtime;

void gd_active_runtime_init(gd_active_runtime *rt, gd_active_engine *engine,
                            gd_audit_log *audit);
void gd_active_runtime_set_sim_safety(gd_active_runtime *rt,
                                      const gd_safety_input *in);
gd_decision gd_active_runtime_process(gd_active_runtime *rt,
                                      gd_active_event *ev,
                                      const gd_bridge_sink *sink,
                                      gd_active_result *res,
                                      uint64_t now_usec);
void gd_active_runtime_refresh(gd_active_runtime *rt, uint64_t now_usec,
                               int force);
void gd_active_runtime_read_screen(gd_active_runtime *rt);
int gd_active_runtime_safety_query(void *user, gd_safety_input *out);

// OS query helpers.
int gd_runtime_foreground_window(int *pid, int *window_id);
int gd_runtime_query_vhid_ids(int64_t *mouse_id, int64_t *kbd_id,
                              int *mouse_known, int *kbd_known);
int gd_runtime_is_ime_sender(pid_t pid, gd_ime_cache *cache);
void gd_runtime_os_version(int *major, int *minor);
int gd_runtime_query_os_safety(gd_active_runtime *rt, gd_safety_input *out);
void gd_runtime_screen_permissions(int *listen_ok, int *post_ok,
                                   int *screen_ok, int *ax_trusted);

#endif // GD_RUNTIME_H
