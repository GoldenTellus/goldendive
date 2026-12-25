// SPDX-License-Identifier: MIT
// gd_bridge_client.c — Real bridge sink (gd_vhid_client AUTH/STATUS/reports).

#include "gd_bridge_client.h"

#include <CoreGraphics/CoreGraphics.h>
#include <stdio.h>
#include <string.h>

void gd_bridge_client_init(gd_bridge_client *b) {
    if (!b) return;
    memset(b, 0, sizeof(*b));
    b->client.fd = -1;
}

static void copy_field(char *dst, size_t cap, const char *src) {
    if (!dst || cap == 0) return;
    if (!src) src = "";
    snprintf(dst, cap, "%s", src);
}

int gd_bridge_client_open(gd_bridge_client *b, const char *manifest,
                          const char *endpoint_override,
                          const char *token_override, int allow_same_uid) {
    if (!b) return -1;
    if (endpoint_override) {
        copy_field(b->endpoint_override, sizeof(b->endpoint_override),
                   endpoint_override);
    }
    if (token_override) {
        copy_field(b->token_override, sizeof(b->token_override),
                   token_override);
    }
    if (manifest) copy_field(b->manifest, sizeof(b->manifest), manifest);
    b->allow_same_uid = allow_same_uid ? 1 : 0;
    if (b->opened) return 0;
    memset(&b->client, 0, sizeof(b->client));
    b->client.fd = -1;
    if (gd_vhid_client_open(&b->client, b->manifest[0] ? b->manifest : NULL,
                            b->endpoint_override[0] ? b->endpoint_override
                                                    : NULL,
                            b->token_override[0] ? b->token_override : NULL,
                            b->allow_same_uid) != 0) {
        copy_field(b->detail, sizeof(b->detail), "bridge_open_or_auth_failed");
        return -1;
    }
    b->opened = 1;
    b->status_ok = 0;
    copy_field(b->detail, sizeof(b->detail), "opened");
    return 0;
}

static void note_reply(gd_bridge_client *b, const SDBridgeReply *rep) {
    if (!b || !rep) return;
    b->connected = rep->connected ? 1 : 0;
    b->driver_activated = rep->driver_activated ? 1 : 0;
    b->driver_connected = rep->driver_connected ? 1 : 0;
    b->version_mismatch = rep->version_mismatch ? 1 : 0;
    b->kbd_ready = rep->kbd_ready ? 1 : 0;
    b->pointing_ready = rep->pointing_ready ? 1 : 0;
    b->bridge_pid = rep->bridge_pid;
    b->reports_sent = rep->reports_sent;
    b->reports_failed = rep->reports_failed;
}

static int request_failed(gd_bridge_client *b, const char *detail) {
    if (b) {
        b->opened = 0;
        b->status_ok = 0;
        b->connected = 0;
        gd_vhid_client_close(&b->client);
        copy_field(b->detail, sizeof(b->detail), detail);
    }
    return -1;
}

static int ensure_open(gd_bridge_client *b) {
    if (!b) return -1;
    if (b->opened) return 0;
    return gd_bridge_client_open(b, NULL, NULL, NULL, b->allow_same_uid);
}

int gd_bridge_client_status(gd_bridge_client *b, SDBridgeReply *out_reply) {
    if (!b) return -1;
    if (ensure_open(b) != 0) return -1;
    SDBridgeReply rep;
    memset(&rep, 0, sizeof(rep));
    int rc = gd_vhid_client_status(&b->client, &rep);
    if (rc != 0) {
        b->reports_failed++;
        return request_failed(b, "status_request_failed");
    }
    note_reply(b, &rep);
    b->status_ok = 1;
    copy_field(b->detail, sizeof(b->detail), "status_ok");
    if (out_reply) *out_reply = rep;
    return 0;
}

int gd_bridge_client_reset(gd_bridge_client *b) {
    if (!b || ensure_open(b) != 0) return -1;
    SDBridgeReply rep;
    memset(&rep, 0, sizeof(rep));
    if (gd_vhid_client_reset(&b->client, &rep) != 0) {
        b->reports_failed++;
        return request_failed(b, "reset_request_failed");
    }
    note_reply(b, &rep);
    b->reports_sent++;
    return 0;
}

int gd_bridge_client_keyboard(gd_bridge_client *b, uint8_t modifiers,
                              const uint8_t keys6[6]) {
    if (!b || ensure_open(b) != 0) return -1;
    SDBridgeReply rep;
    memset(&rep, 0, sizeof(rep));
    if (gd_vhid_client_keyboard(&b->client, modifiers, keys6, &rep) != 0) {
        b->reports_failed++;
        return request_failed(b, "keyboard_request_failed");
    }
    note_reply(b, &rep);
    b->reports_sent++;
    return 0;
}

int gd_bridge_client_pointing(gd_bridge_client *b, uint32_t buttons, int8_t dx,
                              int8_t dy, int8_t wheel_y, int8_t wheel_x) {
    if (!b || ensure_open(b) != 0) return -1;
    SDBridgeReply rep;
    memset(&rep, 0, sizeof(rep));
    if (gd_vhid_client_pointing(&b->client, buttons, dx, dy, wheel_y, wheel_x,
                                &rep) != 0) {
        b->reports_failed++;
        return request_failed(b, "pointing_request_failed");
    }
    note_reply(b, &rep);
    b->reports_sent++;
    if (b->cursor_known) {
        b->cursor_x += (double)dx;
        b->cursor_y += (double)dy;
    }
    return 0;
}

int gd_bridge_client_warp(gd_bridge_client *b, double x, double y) {
    if (!b) return -1;
    CGWarpMouseCursorPosition(CGPointMake(x, y));
    b->cursor_x = x;
    b->cursor_y = y;
    b->cursor_known = 1;
    return 0;
}

int gd_bridge_client_cursor_pos(gd_bridge_client *b, double *x, double *y) {
    CGEventRef ev = CGEventCreate(NULL);
    if (!ev) return -1;
    CGPoint p = CGEventGetLocation(ev);
    CFRelease(ev);
    if (x) *x = p.x;
    if (y) *y = p.y;
    if (b) {
        b->cursor_x = p.x;
        b->cursor_y = p.y;
        b->cursor_known = 1;
    }
    return 0;
}

void gd_bridge_client_close(gd_bridge_client *b) {
    if (!b) return;
    if (b->opened) gd_vhid_client_close(&b->client);
    b->opened = 0;
    b->status_ok = 0;
    b->connected = 0;
    memset(b->client.token, 0, sizeof(b->client.token));
}

int gd_bridge_client_ready(const gd_bridge_client *b) {
    return b && b->opened && b->status_ok && b->connected && b->kbd_ready &&
           b->pointing_ready;
}

static int sink_status(void *user, SDBridgeReply *out) {
    return gd_bridge_client_status((gd_bridge_client *)user, out);
}
static int sink_reset(void *user) {
    return gd_bridge_client_reset((gd_bridge_client *)user);
}
static int sink_keyboard(void *user, uint8_t mods, const uint8_t keys6[6]) {
    return gd_bridge_client_keyboard((gd_bridge_client *)user, mods, keys6);
}
static int sink_pointing(void *user, uint32_t buttons, int8_t dx, int8_t dy,
                         int8_t wy, int8_t wx) {
    return gd_bridge_client_pointing((gd_bridge_client *)user, buttons, dx, dy,
                                     wy, wx);
}
static int sink_warp(void *user, double x, double y) {
    return gd_bridge_client_warp((gd_bridge_client *)user, x, y);
}
static int sink_cursor_pos(void *user, double *x, double *y) {
    return gd_bridge_client_cursor_pos((gd_bridge_client *)user, x, y);
}

void gd_bridge_sink_for_client(gd_bridge_sink *sink, gd_bridge_client *b) {
    if (!sink) return;
    memset(sink, 0, sizeof(*sink));
    sink->user = b;
    sink->status = sink_status;
    sink->reset_all = sink_reset;
    sink->keyboard = sink_keyboard;
    sink->pointing = sink_pointing;
    sink->warp = sink_warp;
    sink->cursor_pos = sink_cursor_pos;
}
