// SPDX-License-Identifier: MIT
// gd_status.h — Status/counters JSON for worker CLI and control socket.

#ifndef GD_STATUS_H
#define GD_STATUS_H

#include "gd_active.h"
#include "gd_bridge_client.h"
#include "gd_runtime.h"

#include <stddef.h>
#include <stdio.h>

typedef struct {
    const char *mode;      // "status" | "run" | "once"
    int dry_run;
    int simulate;

    int listen_access;
    int post_access;
    int screen_capture_access;
    int ax_trusted;
    int macos_major;
    int macos_minor;

    unsigned taps_created_mask;
    int taps_ready;
    int prereqs_ready;
    int rebuilds;
    uint64_t disabled_count;

    int bridge_ready;
    int bridge_connected;
    int kbd_ready;
    int pointing_ready;
    int driver_activated;
    int driver_connected;
    int version_mismatch;
    int bridge_pid;
    uint64_t reports_sent;
    uint64_t reports_failed;
    char bridge_detail[160];
    char bridge_kind[32];  // "vhid" | "dry" | "none"

    int audit_enabled;
    uint64_t audit_lines;
    uint64_t audit_dropped;
    char audit_path[512];
    char control_socket[256];

    int safety_require_confirmation;
    int safety_high_risk;
    int safety_confirmation_pending;
    uint64_t safety_confirmation_remaining_ms;
    char detail[160];
} gd_status_snapshot;

void gd_status_fill_defaults(gd_status_snapshot *s,
                             const gd_active_runtime *rt,
                             const gd_bridge_client *b);
void gd_status_write_json(FILE *out, const gd_status_snapshot *s,
                          const gd_active_engine *e);

#endif // GD_STATUS_H
