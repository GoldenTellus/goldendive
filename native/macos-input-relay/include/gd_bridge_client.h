// SPDX-License-Identifier: MIT
// gd_bridge_client.h — Real gd_vhid_client-backed bridge sink + dry-run sink.
//
// Real path: AUTH-first connection (gd_vhid_client), STATUS readiness query,
// KEYBOARD/POINTING/RESET reports, cursor polling and warp fallback. Tokens
// are never copied out or logged.
// Dry path: bounded in-memory recorder for --dry-run/tests; no OS input or
// socket writes.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_BRIDGE_CLIENT_H
#define GD_BRIDGE_CLIENT_H

#include "gd_active.h"
#include "gd_vhid_client.h"

#include <stdio.h>

typedef struct {
    gd_vhid_client client;
    int opened;
    int status_ok;
    int connected;
    int kbd_ready;
    int pointing_ready;
    int driver_activated;
    int driver_connected;
    int version_mismatch;
    int bridge_pid;
    uint64_t reports_sent;
    uint64_t reports_failed;
    char manifest[512];
    char endpoint_override[512];
    char token_override[512];
    int allow_same_uid;
    char detail[160];
    double cursor_x;
    double cursor_y;
    int cursor_known;
} gd_bridge_client;

void gd_bridge_client_init(gd_bridge_client *b);
int gd_bridge_client_open(gd_bridge_client *b, const char *manifest,
                          const char *endpoint_override,
                          const char *token_override, int allow_same_uid);
int gd_bridge_client_status(gd_bridge_client *b, SDBridgeReply *out_reply);
int gd_bridge_client_reset(gd_bridge_client *b);
int gd_bridge_client_keyboard(gd_bridge_client *b, uint8_t modifiers,
                              const uint8_t keys6[6]);
int gd_bridge_client_pointing(gd_bridge_client *b, uint32_t buttons, int8_t dx,
                              int8_t dy, int8_t wheel_y, int8_t wheel_x);
int gd_bridge_client_warp(gd_bridge_client *b, double x, double y);
int gd_bridge_client_cursor_pos(gd_bridge_client *b, double *x, double *y);
void gd_bridge_client_close(gd_bridge_client *b);
int gd_bridge_client_ready(const gd_bridge_client *b);
void gd_bridge_sink_for_client(gd_bridge_sink *sink, gd_bridge_client *b);

// Bounded dry-run recorder.
#define GD_DRY_REPORT_CAP 128
enum {
    GD_DRY_KIND_RESET = 1,
    GD_DRY_KIND_KEYBOARD = 2,
    GD_DRY_KIND_POINTING = 3,
    GD_DRY_KIND_WARP = 4,
};

typedef struct {
    int kind;
    uint8_t modifiers;
    uint8_t keys6[GD_RELAY_KEYS6];
    uint32_t buttons;
    int8_t dx;
    int8_t dy;
    int8_t wheel_y;
    int8_t wheel_x;
    double x;
    double y;
} gd_dry_report;

typedef struct {
    gd_dry_report reports[GD_DRY_REPORT_CAP];
    int count;
    uint64_t dropped;
    int resets;
    int keyboards;
    int pointings;
    int warps;
    double cursor_x;
    double cursor_y;
} gd_dry_sink;

void gd_dry_sink_init(gd_dry_sink *d, double x, double y);
void gd_dry_sink_bind(gd_bridge_sink *sink, gd_dry_sink *d);
int gd_dry_sink_write_json(FILE *out, const gd_dry_sink *d);

#endif // GD_BRIDGE_CLIENT_H
