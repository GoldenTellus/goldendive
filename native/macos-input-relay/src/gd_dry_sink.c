// SPDX-License-Identifier: MIT
// gd_dry_sink.c — Bounded in-memory dry-run/mock sink (no OS input or socket).

#include "gd_bridge_client.h"

#include <stdio.h>
#include <string.h>

void gd_dry_sink_init(gd_dry_sink *d, double x, double y) {
    if (!d) return;
    memset(d, 0, sizeof(*d));
    d->cursor_x = x;
    d->cursor_y = y;
}

static gd_dry_report *dry_append(gd_dry_sink *d) {
    if (d->count >= GD_DRY_REPORT_CAP) {
        d->dropped++;
        return NULL;
    }
    gd_dry_report *r = &d->reports[d->count++];
    memset(r, 0, sizeof(*r));
    return r;
}

static int dry_reset(void *user) {
    gd_dry_sink *d = (gd_dry_sink *)user;
    d->resets++;
    gd_dry_report *r = dry_append(d);
    if (r) r->kind = GD_DRY_KIND_RESET;
    return 0;
}

static int dry_keyboard(void *user, uint8_t mods, const uint8_t keys6[6]) {
    gd_dry_sink *d = (gd_dry_sink *)user;
    d->keyboards++;
    gd_dry_report *r = dry_append(d);
    if (r) {
        r->kind = GD_DRY_KIND_KEYBOARD;
        r->modifiers = mods;
        memcpy(r->keys6, keys6, GD_RELAY_KEYS6);
    }
    return 0;
}

static int dry_pointing(void *user, uint32_t buttons, int8_t dx, int8_t dy,
                        int8_t wy, int8_t wx) {
    gd_dry_sink *d = (gd_dry_sink *)user;
    d->pointings++;
    d->cursor_x += (double)dx;
    d->cursor_y += (double)dy;
    gd_dry_report *r = dry_append(d);
    if (r) {
        r->kind = GD_DRY_KIND_POINTING;
        r->buttons = buttons;
        r->dx = dx;
        r->dy = dy;
        r->wheel_y = wy;
        r->wheel_x = wx;
    }
    return 0;
}

static int dry_warp(void *user, double x, double y) {
    gd_dry_sink *d = (gd_dry_sink *)user;
    d->warps++;
    d->cursor_x = x;
    d->cursor_y = y;
    gd_dry_report *r = dry_append(d);
    if (r) {
        r->kind = GD_DRY_KIND_WARP;
        r->x = x;
        r->y = y;
    }
    return 0;
}

static int dry_cursor_pos(void *user, double *x, double *y) {
    gd_dry_sink *d = (gd_dry_sink *)user;
    if (x) *x = d->cursor_x;
    if (y) *y = d->cursor_y;
    return 0;
}

void gd_dry_sink_bind(gd_bridge_sink *sink, gd_dry_sink *d) {
    if (!sink) return;
    memset(sink, 0, sizeof(*sink));
    sink->user = d;
    sink->reset_all = dry_reset;
    sink->keyboard = dry_keyboard;
    sink->pointing = dry_pointing;
    sink->warp = dry_warp;
    sink->cursor_pos = dry_cursor_pos;
}

int gd_dry_sink_write_json(FILE *out, const gd_dry_sink *d) {
    if (!out || !d) return -1;
    fprintf(out, "{\"resets\":%d,\"keyboards\":%d,\"pointings\":%d,"
                 "\"warps\":%d,\"dropped\":%llu,\"cursor\":[%.2f,%.2f],"
                 "\"reports\":[",
            d->resets, d->keyboards, d->pointings, d->warps,
            (unsigned long long)d->dropped, d->cursor_x, d->cursor_y);
    for (int i = 0; i < d->count; i++) {
        const gd_dry_report *r = &d->reports[i];
        if (i) fputc(',', out);
        if (r->kind == GD_DRY_KIND_RESET) {
            fputs("{\"op\":\"reset\"}", out);
        } else if (r->kind == GD_DRY_KIND_KEYBOARD) {
            fprintf(out,
                    "{\"op\":\"keyboard\",\"modifiers\":%u,\"keys\":[%u,%u,%u,%u,%u,%u]}",
                    (unsigned)r->modifiers, (unsigned)r->keys6[0],
                    (unsigned)r->keys6[1], (unsigned)r->keys6[2],
                    (unsigned)r->keys6[3], (unsigned)r->keys6[4],
                    (unsigned)r->keys6[5]);
        } else if (r->kind == GD_DRY_KIND_POINTING) {
            fprintf(out,
                    "{\"op\":\"pointing\",\"buttons\":%u,\"dx\":%d,\"dy\":%d,"
                    "\"wheel_y\":%d,\"wheel_x\":%d}",
                    (unsigned)r->buttons, (int)r->dx, (int)r->dy,
                    (int)r->wheel_y, (int)r->wheel_x);
        } else if (r->kind == GD_DRY_KIND_WARP) {
            fprintf(out, "{\"op\":\"warp\",\"x\":%.2f,\"y\":%.2f}", r->x, r->y);
        }
    }
    fputs("]}", out);
    return 0;
}
