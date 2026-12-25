// SPDX-License-Identifier: MIT
// probe_matrix_exec.c — live T1/T2/T3/T5 visibility execution for the matrix.

#include "probe_matrix.h"
#include "probe_matrix_target.h"
#include "gd_event.h"
#include "gd_inject.h"
#include "gd_probe_target.h"
#include "gd_skylight.h"

#include <math.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define EXEC_MAX_EVENTS 1024

typedef struct {
    gd_listen_taps *taps;
    gd_listen_event events[EXEC_MAX_EVENTS];
    int count;
} exec_state;

static void on_exec_event(const gd_listen_event *ev, void *user) {
    exec_state *st = (exec_state *)user;
    if (st->count < EXEC_MAX_EVENTS) st->events[st->count++] = *ev;
}
static unsigned tap_bit(int32_t tap_id) {
    if (tap_id == 1) return 1u << 0;
    if (tap_id == 2) return 1u << 1;
    if (tap_id == 3) return 1u << 2;
    return 0;
}
static int is_mouse_type(int32_t t) {
    switch (t) {
        case GD_EVT_MOUSE_MOVED: case GD_EVT_LEFT_DOWN: case GD_EVT_LEFT_UP:
        case GD_EVT_RIGHT_DOWN: case GD_EVT_RIGHT_UP: case GD_EVT_OTHER_DOWN:
        case GD_EVT_OTHER_UP: case GD_EVT_LEFT_DRAGGED:
        case GD_EVT_RIGHT_DRAGGED: case GD_EVT_OTHER_DRAGGED: return 1;
        default: return 0;
    }
}
static int match_event(const gd_inject_spec *spec, const gd_listen_event *rec) {
    if (spec->path == GD_INJ_SYSTEM_DEFINED &&
        (rec->type != GD_EVT_SYSTEM_DEFINED ||
         (spec->apply_fields && spec->set_f42 != 0 && rec->f42 != spec->set_f42))) return 0;
    int32_t et = spec->event_type;
    if (et == GD_EVT_SYSTEM_DEFINED) return rec->type == GD_EVT_SYSTEM_DEFINED;
    if (et == GD_EVT_KEY_DOWN || et == GD_EVT_KEY_UP || et == 0) {
        if (rec->type != GD_EVT_KEY_DOWN && rec->type != GD_EVT_KEY_UP) return 0;
        return rec->keycode == spec->keycode;
    }
    if (et == GD_EVT_FLAGS_CHANGED)
        return rec->type == GD_EVT_FLAGS_CHANGED && rec->keycode == spec->keycode;
    if (et == GD_EVT_SCROLL_WHEEL) return rec->type == GD_EVT_SCROLL_WHEEL;
    if (is_mouse_type(et)) {
        if (rec->type != et) return 0;
        if (spec->has_point &&
            (fabs(rec->x - spec->x) > 6.0 || fabs(rec->y - spec->y) > 6.0)) return 0;
        return 1;
    }
    return 0;
}
static void pump(matrix_ctx *ctx, int ms) {
    exec_state *st = (exec_state *)ctx->exec;
    if (st && st->taps) gd_listen_taps_run(st->taps, ms);
}
static int inject_observe(matrix_ctx *ctx, const gd_inject_spec *spec,
                          gd_inject_result *res, gd_listen_event *first,
                          int *out_count, unsigned *out_mask) {
    exec_state *st = (exec_state *)ctx->exec;
    int start = st ? st->count : 0;
    gd_inject_result_init(res);
    gd_inject_once(spec, res);
    pump(ctx, 170);
    int count = 0;
    unsigned mask = 0;
    if (st) {
        for (int i = start; i < st->count; i++) {
            if (!match_event(spec, &st->events[i])) continue;
            if (count == 0 && first) *first = st->events[i];
            mask |= tap_bit(st->events[i].tap_id);
            count++;
        }
    }
    if (out_count) *out_count = count;
    if (out_mask) *out_mask = mask;
    return res->ok ? 0 : -1;
}
static void mark_visibility(matrix_ctx *ctx, matrix_row *row, int count,
                            unsigned mask, const gd_listen_event *first,
                            gd_degraded_reason invisible_reason) {
    row_set_observed(row, count > 0 ? first : NULL, count, mask);
    if (count > 0) { row_set_status(row, "observed"); return; }
    row_set_status(row, "not_observed");
    if (invisible_reason != GD_DEGRADED_NONE) row_set_degraded(ctx, row, invisible_reason);
}
static int need_target(matrix_ctx *ctx, matrix_row *row) {
    if (ctx->target_pid > 0) return 1;
    row_set_status(row, "skipped");
    row_note(row, "target_pid_required: pass --spawn-target or --target-pid");
    return 0;
}
static int need_flag(int enabled, matrix_row *row, const char *flag) {
    if (enabled) return 1;
    row_set_status(row, "skipped");
    row_note(row, "requires %s", flag);
    return 0;
}
static gd_inject_spec base_spec(gd_inject_path path) {
    gd_inject_spec s;
    gd_inject_spec_init(&s);
    s.path = path;
    s.source_kind = GD_SRC_HID;
    return s;
}
static void exec_t1(matrix_ctx *ctx) {
    matrix_row *r = matrix_find_row(ctx, "T1");
    if (!r) return;
    if (!need_flag(ctx->allow_global, r, "--allow-global") || !need_target(ctx, r)) return;
    gd_inject_spec s = base_spec(GD_INJ_HID);
    s.event_type = GD_EVT_MOUSE_MOVED;
    s.has_point = 1; s.x = ctx->target_cx; s.y = ctx->target_cy;
    gd_inject_result res; gd_listen_event first; int count = 0; unsigned mask = 0;
    inject_observe(ctx, &s, &res, &first, &count, &mask);
    if (!res.ok) { row_set_status(r, "error"); row_note(r, "inject: %s", res.detail); return; }
    mark_visibility(ctx, r, count, mask, &first, GD_DEGRADED_NONE);
    if (count == 0) row_note(r, "foreground HID mouse-move not observed by any tap");
}
static void exec_t2_case(matrix_ctx *ctx, const char *id, int want_foreground,
                         int keyboard) {
    matrix_row *r = matrix_find_row(ctx, id);
    if (!r || !need_target(ctx, r)) return;
    int target_fg = (ctx->frontmost_pid == ctx->target_pid);
    if (want_foreground != target_fg) {
        row_set_status(r, "skipped");
        row_note(r, want_foreground ? "target_not_foreground" : "target_is_foreground");
        return;
    }
    gd_inject_spec s = base_spec(GD_INJ_POSTPID);
    s.target_pid = (pid_t)ctx->target_pid;
    if (keyboard) {
        s.event_type = GD_EVT_KEY_DOWN;
        s.keycode = 0x00; // keycode only; target has no text field
    } else {
        s.event_type = GD_EVT_MOUSE_MOVED;
        s.has_point = 1; s.x = ctx->target_cx; s.y = ctx->target_cy;
    }
    gd_inject_result res; gd_listen_event first; int count = 0; unsigned mask = 0;
    inject_observe(ctx, &s, &res, &first, &count, &mask);
    if (!res.ok) { row_set_status(r, "error"); row_note(r, "inject: %s", res.detail); return; }
    mark_visibility(ctx, r, count, mask, &first,
                    keyboard ? GD_DEGRADED_POSTTOPID_KEYBOARD : GD_DEGRADED_POSTTOPID_MOUSE);
}
static void exec_t2(matrix_ctx *ctx) {
    exec_t2_case(ctx, "T2.fg_keyboard", 1, 1);
    exec_t2_case(ctx, "T2.bg_keyboard", 0, 1);
    exec_t2_case(ctx, "T2.bg_mouse", 0, 0);
    exec_t2_case(ctx, "T2.fg_mouse", 1, 0);
    matrix_row *ru = matrix_find_row(ctx, "T2.fg_mouse_unconfirmed");
    if (ru && !need_target(ctx, ru)) return;
}
static void exec_t3(matrix_ctx *ctx) {
    matrix_row *rk = matrix_find_row(ctx, "T3.skylight_keyboard");
    matrix_row *rm = matrix_find_row(ctx, "T3.skylight_mouse");
    matrix_row *rs = matrix_find_row(ctx, "T3.skylight_scroll");
    matrix_row *rr = matrix_find_row(ctx, "T3.slps");
    matrix_row *rows[4] = { rk, rm, rs, rr };
    if (!ctx->allow_skylight) {
        for (int i = 0; i < 4; i++)
            if (rows[i]) need_flag(0, rows[i], "--allow-skylight");
        return;
    }
    for (int i = 0; i < 4; i++) if (rows[i] && !need_target(ctx, rows[i])) return;

    gd_inject_result res; gd_listen_event first; int count = 0; unsigned mask = 0;
    gd_inject_spec sk = base_spec(GD_INJ_SKYLIGHT_KEY);
    sk.target_pid = (pid_t)ctx->target_pid; sk.event_type = GD_EVT_KEY_DOWN; sk.keycode = 0x00;
    inject_observe(ctx, &sk, &res, &first, &count, &mask);
    if (!res.ok) { row_set_status(rk, res.status); row_note(rk, "%s", res.detail); row_set_degraded(ctx, rk, GD_DEGRADED_SKYLIGHT_KEYBOARD); }
    else mark_visibility(ctx, rk, count, mask, &first, GD_DEGRADED_SKYLIGHT_KEYBOARD);

    gd_inject_spec sm = base_spec(GD_INJ_SKYLIGHT_MOUSE);
    sm.target_pid = (pid_t)ctx->target_pid; sm.event_type = GD_EVT_MOUSE_MOVED;
    sm.has_point = 1; sm.x = ctx->target_cx; sm.y = ctx->target_cy;
    inject_observe(ctx, &sm, &res, &first, &count, &mask);
    if (!res.ok) { row_set_status(rm, res.status); row_note(rm, "%s", res.detail); row_set_degraded(ctx, rm, GD_DEGRADED_SKYLIGHT_MOUSE); }
    else mark_visibility(ctx, rm, count, mask, &first, GD_DEGRADED_SKYLIGHT_MOUSE);

    gd_inject_spec ss = base_spec(GD_INJ_SKYLIGHT_SCROLL);
    ss.target_pid = (pid_t)ctx->target_pid; ss.event_type = GD_EVT_SCROLL_WHEEL;
    ss.scroll_dy = -1; ss.has_point = 1; ss.x = ctx->target_cx; ss.y = ctx->target_cy;
    inject_observe(ctx, &ss, &res, &first, &count, &mask);
    if (!res.ok) { row_set_status(rs, res.status); row_note(rs, "%s", res.detail); row_set_degraded(ctx, rs, GD_DEGRADED_SKYLIGHT_SCROLL); }
    else mark_visibility(ctx, rs, count, mask, &first, GD_DEGRADED_SKYLIGHT_SCROLL);

    gd_inject_spec sl = base_spec(GD_INJ_SLPS);
    sl.target_pid = (pid_t)ctx->target_pid;
    sl.window_id = ctx->target_window_id;
    sl.slps_active = 1;
    inject_observe(ctx, &sl, &res, &first, &count, &mask);
    if (!res.ok) {
        row_set_status(rr, res.status);
        row_note(rr, "%s", res.detail);
        row_set_degraded(ctx, rr, GD_DEGRADED_SLPS);
    } else {
        row_set_observed(rr, NULL, count, mask);
        row_set_status(rr, count > 0 ? "observed" : "not_observed");
        row_note(rr, "SLPS record delivered (non-CGEvent); not expected in CGEvent taps");
        if (count == 0) row_set_degraded(ctx, rr, GD_DEGRADED_SLPS);
    }
}
static void exec_t5_case(matrix_ctx *ctx, const char *id, int post_location,
                         int needs_global) {
    matrix_row *r = matrix_find_row(ctx, id);
    if (!r) return;
    if (needs_global && !need_flag(ctx->allow_global, r, "--allow-global")) return;
    if (post_location == GD_POST_PID && !need_target(ctx, r)) return;
    static int64_t tag_seq = 0x54550000;
    gd_inject_spec s = base_spec(GD_INJ_SYSTEM_DEFINED);
    s.event_type = GD_EVT_SYSTEM_DEFINED;
    s.post_location = post_location;
    s.target_pid = (pid_t)ctx->target_pid;
    s.source_kind = GD_SRC_PRIVATE;
    s.apply_fields = 1;
    s.set_f42 = ++tag_seq;
    s.set_f45 = 1;
    gd_inject_result res; gd_listen_event first; int count = 0; unsigned mask = 0;
    inject_observe(ctx, &s, &res, &first, &count, &mask);
    if (!res.ok) { row_set_status(r, "error"); row_note(r, "inject: %s", res.detail); return; }
    mark_visibility(ctx, r, count, mask, &first, GD_DEGRADED_NONE);
    if (count == 0 && post_location != GD_POST_ANNOTATED) {
        row_set_degraded(ctx, r, GD_DEGRADED_SYSTEM_DEFINED);
    }
    if (post_location == GD_POST_ANNOTATED && count == 0) {
        row_note(r, "Annotated tap may exclude SystemDefined on macOS 14+");
    }
}

int matrix_execute(matrix_ctx *ctx) {
    exec_state *st = (exec_state *)calloc(1, sizeof(*st));
    if (!st) return -1;
    ctx->exec = st;
    char err[256] = {0};
    unsigned created = 0;
    if (gd_listen_taps_create(GD_LISTEN_ALL, on_exec_event, st, &st->taps,
                              &created, err, sizeof(err)) == 0) {
        ctx->listen_created_mask = (int)created;
    } else {
        ctx->listen_created_mask = 0;
        gd_degraded_inc(&ctx->degraded, GD_DEGRADED_TAP_NOT_LISTENING);
    }
    if (ctx->listen_created_mask == 0) {
        const char *ids[] = {
            "T1", "T2.fg_keyboard", "T2.bg_keyboard", "T2.bg_mouse", "T2.fg_mouse",
            "T2.fg_mouse_unconfirmed", "T3.skylight_keyboard", "T3.skylight_mouse",
            "T3.skylight_scroll", "T3.slps", "T5.hid", "T5.session",
            "T5.annotated", "T5.postpid"
        };
        for (size_t i = 0; i < sizeof(ids) / sizeof(ids[0]); i++) {
            matrix_row *r = matrix_find_row(ctx, ids[i]);
            if (!r) continue;
            row_set_status(r, "blocked");
            row_note(r, "tap_not_listening: listen-only taps could not be created");
            row_set_degraded(ctx, r, GD_DEGRADED_TAP_NOT_LISTENING);
        }
        if (st->taps) gd_listen_taps_destroy(st->taps);
        free(st);
        ctx->exec = NULL;
        return 0;
    }
    matrix_prepare_target(ctx);
    usleep(250000);
    ctx->frontmost_pid = gd_probe_frontmost_pid();

    exec_t1(ctx);
    exec_t2(ctx);
    exec_t3(ctx);
    exec_t5_case(ctx, "T5.hid", GD_POST_HID, 1);
    exec_t5_case(ctx, "T5.session", GD_POST_SESSION, 1);
    exec_t5_case(ctx, "T5.annotated", GD_POST_ANNOTATED, 1);
    exec_t5_case(ctx, "T5.postpid", GD_POST_PID, 0);

    matrix_row *r4 = matrix_find_row(ctx, "T4.ime");
    if (r4) row_note(r4, "live IME injection skipped (would require an IME sender process)");
    matrix_cleanup_target(ctx);
    if (st->taps) gd_listen_taps_destroy(st->taps);
    free(st);
    ctx->exec = NULL;
    return 0;
}
