// SPDX-License-Identifier: MIT
// gd_audit.h — Bounded 0600 JSONL audit log for active relay decisions.
//
// Audit records carry event/decision metadata and field numbers only: never
// key characters, Unicode text, clipboard content, passwords or bridge tokens.
// Files are opened O_NOFOLLOW, validated as 0600 regular files owned by the
// current user, and capped at a caller-provided byte budget.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_AUDIT_H
#define GD_AUDIT_H

#include "gd_active.h"

#include <stdint.h>

#define GD_AUDIT_DEFAULT_MAX_BYTES (1024ULL * 1024ULL)
#define GD_AUDIT_LINE_MAX          640

typedef struct {
    int fd;
    int enabled;
    uint64_t max_bytes;
    uint64_t bytes_written;
    uint64_t lines_written;
    uint64_t dropped;
    char path[512];
    char detail[128];
} gd_audit_log;

int gd_audit_open(gd_audit_log *a, const char *path, uint64_t max_bytes);
void gd_audit_close(gd_audit_log *a);

// Append one JSONL decision record. Returns 0 on success, -1 when disabled,
// over budget, or the write fails (bounded: counts as dropped).
int gd_audit_event(gd_audit_log *a, uint64_t seq, const gd_active_event *ev,
                   const gd_active_result *res, const char *tag);

#endif // GD_AUDIT_H
