// SPDX-License-Identifier: MIT
// gd_worker.h — macos-input-relay-worker CLI options and entry points.

#ifndef GD_WORKER_H
#define GD_WORKER_H

#include "gd_active.h"
#include "gd_active_taps.h"
#include "gd_audit.h"
#include "gd_bridge_client.h"
#include "gd_control.h"
#include "gd_runtime.h"
#include "gd_status.h"

#include <stddef.h>
#include <stdint.h>

#define GD_WORKER_MAX_EVENTS 32
#define GD_WORKER_MAX_WHITELIST 8

typedef struct {
    int status_mode;
    int run_mode;
    int dry_run;
    int once;
    int json;
    int mock_bridge;
    int duration_ms;
    const char *manifest;
    const char *endpoint_file;
    const char *token_file;
    int allow_same_uid;
    int allow_simulate_inject;
    const char *audit_path;
    int no_audit;
    uint64_t audit_max_bytes;
    const char *control_socket;
    int no_control;
    int no_safety;
    int require_confirmation;
    int high_risk;
    int no_taps; // test/diagnostic: run control loop without creating taps
    int whitelist_self;
    const char *whitelists[GD_WORKER_MAX_WHITELIST];
    int whitelist_count;
    const char *simulates[GD_WORKER_MAX_EVENTS];
    int simulate_count;
    const char *simulate_safety;
    uint64_t event_time_usec;
    int generation;
    int foreground_pid;
    int frontmost_window_id;
    double cursor_x;
    double cursor_y;
    int cursor_xy_set;
    int converge_sync; // -1 auto
    int warp_fallback;
    double warp_threshold;
} gd_worker_opts;

void gd_worker_opts_init(gd_worker_opts *o);
int gd_worker_parse_args(int argc, char **argv, gd_worker_opts *o, char *err,
                         size_t errcap);
void gd_worker_usage(void);

int gd_worker_parse_event(const char *spec, uint64_t ts_usec,
                          gd_active_event *ev, char *err, size_t errcap);
int gd_worker_parse_whitelist(const char *spec, gd_sender_identity *id);
int gd_worker_parse_safety(const char *spec, gd_safety_input *in);
int gd_worker_add_self_whitelist(gd_active_engine *e);

int gd_worker_status(const gd_worker_opts *o);
int gd_worker_run(const gd_worker_opts *o);
int gd_worker_run_sim(const gd_worker_opts *o);
int gd_worker_live_run(const gd_worker_opts *o);

int gd_worker_setup_engine(const gd_worker_opts *o, gd_active_engine *e,
                           gd_active_runtime *rt, gd_audit_log *audit,
                           int simulate, char *err, size_t errcap);
void gd_worker_write_result_json(FILE *out, const gd_active_event *ev,
                                 const gd_active_result *res);
void gd_worker_fill_status(gd_status_snapshot *s, const gd_worker_opts *o,
                           const gd_active_runtime *rt,
                           const gd_bridge_client *b,
                           const gd_audit_log *a,
                           const gd_active_taps *taps,
                           const char *control_socket, const char *mode,
                           const char *detail);
void gd_worker_default_audit_path(char *out, size_t cap, int uid);

#endif // GD_WORKER_H
