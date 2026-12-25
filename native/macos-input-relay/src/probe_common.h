// SPDX-License-Identifier: MIT
// probe_common.h — shared CLI/status helpers for macos-input-probe.

#ifndef GD_PROBE_COMMON_H
#define GD_PROBE_COMMON_H

#include "gd_vhid_client.h"

#include <stdint.h>
#include <stdio.h>

typedef struct {
    const char *manifest;
    const char *endpoint_override;
    const char *token_override;
    int allow_same_uid;
} probe_opts;

typedef struct {
    int manifest_ok;
    int bridge_open;
    int bridge_ok;
    int connected;
    int driver_activated;
    int driver_connected;
    int kbd_ready;
    int pointing_ready;
    int version_mismatch;
    int bridge_pid;
    uint64_t reports_sent;
    uint64_t reports_failed;
    int64_t vhid_mouse_dev_id;
    int64_t vhid_kbd_dev_id;
    char endpoint_file[512];
    char token_file[512];
    char detail[160];
} probe_bridge_status;

const char *probe_arg(int argc, char **argv, const char *name);
int probe_flag(int argc, char **argv, const char *name);
long long probe_arg_ll(int argc, char **argv, const char *name, long long def);
void probe_opts_from_args(int argc, char **argv, probe_opts *opts);
void probe_json_string(FILE *out, const char *s);
void probe_json_bool(FILE *out, int v);
uint64_t probe_now_usec(void);

int probe_bridge_status_query(const probe_opts *opts, probe_bridge_status *st);
void probe_bridge_status_json(FILE *out, const probe_bridge_status *st);
int probe_query_vhid_dev_ids(int64_t *mouse_id, int64_t *kbd_id, int *mouse_known,
                             int *kbd_known);

int probe_cmd_status(int argc, char **argv);
int probe_cmd_classify(int argc, char **argv);
int probe_cmd_taps(int argc, char **argv);
int probe_cmd_inject(int argc, char **argv);
int probe_cmd_matrix(int argc, char **argv);
int probe_cmd_target(int argc, char **argv);

#endif // GD_PROBE_COMMON_H
