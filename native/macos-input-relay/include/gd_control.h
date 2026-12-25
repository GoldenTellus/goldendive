// SPDX-License-Identifier: MIT
// gd_control.h — Owner-only control socket (0600) for the active relay worker.
//
// Reuses the secure local endpoint style: $TMPDIR/<name>.sock (0600, or
// GOLDENDIVE_INPUT_RELAY_SOCK override, long-TMPDIR fallback), same-UID peer
// check via getpeereid, bounded request/response, tiny newline JSON protocol.
// Commands: status (read-only counters/state), disarm (force-lock + reset),
// resume (release force-lock + reset), reset (reset-all), quit,
// high-risk on|off (mark whitelisted relay candidates high-risk),
// require-confirmation on|off (require confirmation for every relay
// candidate), and confirm (one-shot 3s confirmation for the next relay
// candidate; cleared by disarm/reset). No command returns text, key
// characters or token material.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_CONTROL_H
#define GD_CONTROL_H

#include <stddef.h>

#define GD_CONTROL_REQ_MAX  512
#define GD_CONTROL_RESP_MAX 8192

typedef struct {
    int (*status_json)(void *user, char *out, size_t cap);
    int (*disarm)(void *user);
    int (*resume)(void *user);
    int (*reset)(void *user);
    int (*quit)(void *user);
    int (*set_high_risk)(void *user, int on);
    int (*set_require_confirmation)(void *user, int on);
    int (*confirm)(void *user);
    void *user;
} gd_control_ops;

typedef struct gd_control_server gd_control_server;

void gd_control_path_default(char *out, size_t cap, int uid);
int gd_control_server_open(gd_control_server **out, const char *path,
                           char *err, size_t errcap);
void gd_control_server_close(gd_control_server *srv);
// Accept and handle at most one pending connection. Returns 0 on success
// (including no pending client), -1 with err set on protocol/handler failure.
int gd_control_server_poll(gd_control_server *srv, const gd_control_ops *ops);

// Client request (used by the worker --status command and tests).
int gd_control_request(const char *path, const char *request_json, char *out,
                       size_t cap);

#endif // GD_CONTROL_H
