// SPDX-License-Identifier: MIT
// probe_matrix_util.c — matrix row helpers and JSON serialization.

#include "probe_matrix.h"
#include "gd_event.h"

#include <stdarg.h>
#include <string.h>
#include <unistd.h>

matrix_row *matrix_add_row(matrix_ctx *ctx, const char *id,
                           const char *scenario, const char *path) {
    if (!ctx || ctx->count >= MATRIX_MAX_ROWS) return NULL;
    matrix_row *r = &ctx->rows[ctx->count++];
    memset(r, 0, sizeof(*r));
    snprintf(r->id, sizeof(r->id), "%s", id ? id : "");
    snprintf(r->scenario, sizeof(r->scenario), "%s", scenario ? scenario : "");
    snprintf(r->path, sizeof(r->path), "%s", path ? path : "");
    r->expected_decision = GD_DECIDE_PASS_UNTOUCHED;
    r->expected_reason = GD_SHAPE_OK;
    r->offline_decision = GD_DECIDE_PASS_UNTOUCHED;
    r->offline_reason = GD_SHAPE_OK;
    return r;
}

matrix_row *matrix_find_row(matrix_ctx *ctx, const char *id) {
    if (!ctx || !id) return NULL;
    for (int i = 0; i < ctx->count; i++) {
        if (strcmp(ctx->rows[i].id, id) == 0) return &ctx->rows[i];
    }
    return NULL;
}

void row_note(matrix_row *row, const char *fmt, ...) {
    if (!row || row->note_count >= MATRIX_MAX_NOTES) return;
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(row->notes[row->note_count], sizeof(row->notes[0]), fmt, ap);
    va_end(ap);
    row->note_count++;
}

void row_set_expected(matrix_row *row, gd_decision decision,
                      gd_shape_reason reason) {
    if (!row) return;
    row->has_expected = 1;
    row->expected_decision = decision;
    row->expected_reason = reason;
}

void row_set_offline(matrix_row *row, const gd_event_fields *ev,
                     const gd_classify_ctx *cctx) {
    if (!row || !ev || !cctx) return;
    gd_shape_reason reason = GD_SHAPE_OK;
    gd_decision d = gd_classify_event(ev, cctx, &reason);
    row->has_offline = 1;
    row->offline_decision = d;
    row->offline_reason = reason;
    if (row->has_expected) {
        row->has_offline_expectation = 1;
        row->offline_ok = (d == row->expected_decision &&
                           reason == row->expected_reason);
        if (row->status[0] == '\0') {
            row_set_status(row, row->offline_ok ? "pass" : "fail");
        }
    } else if (row->status[0] == '\0') {
        row_set_status(row, "classified");
    }
}

void row_set_status(matrix_row *row, const char *status) {
    if (!row) return;
    snprintf(row->status, sizeof(row->status), "%s", status ? status : "");
}

void row_set_degraded(matrix_ctx *ctx, matrix_row *row,
                      gd_degraded_reason reason) {
    if (!row) return;
    row->has_degraded = 1;
    row->degraded = reason;
    if (ctx) gd_degraded_inc(&ctx->degraded, reason);
}

void row_set_observed(matrix_row *row, const gd_listen_event *obs,
                      int count, unsigned tap_mask) {
    if (!row) return;
    row->observed_count = count;
    row->visible_tap_mask = tap_mask;
    if (obs) {
        row->has_observed_fields = 1;
        row->observed = *obs;
    }
}

static void print_obs_fields(FILE *out, const gd_listen_event *e) {
    fprintf(out, "{\"tap_id\":%d,\"type\":%d,\"type_name\":", e->tap_id, e->type);
    probe_json_string(out, gd_event_type_name(e->type));
    fprintf(out,
            ",\"source_state\":%d,\"f40\":%lld,\"f41\":%lld,\"f42\":%lld,\"f45\":%lld,"
            "\"f51\":%lld,\"f87\":%lld,\"f91\":%lld,\"f92\":%lld,\"keycode\":%u,"
            "\"hid_usage\":%u,\"x\":%.2f,\"y\":%.2f}",
            e->source_state, (long long)e->f40, (long long)e->f41,
            (long long)e->f42, (long long)e->f45, (long long)e->f51,
            (long long)e->f87, (long long)e->f91, (long long)e->f92,
            (unsigned)e->keycode, (unsigned)e->hid_usage, e->x, e->y);
}

static void print_row_json(FILE *out, const matrix_row *r) {
    fputs("{\"id\":", out); probe_json_string(out, r->id);
    fputs(",\"scenario\":", out); probe_json_string(out, r->scenario);
    fputs(",\"path\":", out); probe_json_string(out, r->path);
    fputs(",\"status\":", out); probe_json_string(out, r->status);
    if (r->has_expected) {
        fputs(",\"expected\":{\"decision\":", out);
        probe_json_string(out, gd_decision_name(r->expected_decision));
        fputs(",\"reason\":", out);
        probe_json_string(out, gd_shape_reason_name(r->expected_reason));
        fputs("}", out);
    }
    if (r->has_offline) {
        fputs(",\"offline\":{\"decision\":", out);
        probe_json_string(out, gd_decision_name(r->offline_decision));
        fputs(",\"reason\":", out);
        probe_json_string(out, gd_shape_reason_name(r->offline_reason));
        if (r->has_offline_expectation) {
            fputs(",\"ok\":", out); probe_json_bool(out, r->offline_ok);
        }
        fputs("}", out);
    }
    if (r->observed_count > 0 || r->visible_tap_mask != 0 || r->has_observed_fields) {
        fprintf(out, ",\"observed\":{\"count\":%d,\"visible_taps\":[",
                r->observed_count);
        const char *names[3] = { "HID", "Session", "Annotated" };
        int first = 1;
        for (int i = 0; i < 3; i++) {
            if (r->visible_tap_mask & (1u << i)) {
                if (!first) fputc(',', out);
                probe_json_string(out, names[i]);
                first = 0;
            }
        }
        fputs("]", out);
        if (r->has_observed_fields) {
            fputs(",\"fields\":", out);
            print_obs_fields(out, &r->observed);
        }
        fputs("}", out);
    }
    if (r->has_degraded) {
        fputs(",\"degraded\":", out);
        probe_json_string(out, gd_degraded_reason_name(r->degraded));
    }
    if (r->note_count > 0) {
        fputs(",\"notes\":[", out);
        for (int i = 0; i < r->note_count; i++) {
            if (i) fputc(',', out);
            probe_json_string(out, r->notes[i]);
        }
        fputs("]", out);
    }
    fputc('}', out);
}

void matrix_print_json(FILE *out, const matrix_ctx *ctx) {
    fputs("{\"schema\":\"goldendive.input-probe.matrix.v1\",\"ok\":true", out);
    fprintf(out, ",\"mode\":\"%s\"", ctx->execute ? "execute" : "offline");
    fprintf(out, ",\"generated_at_unix\":%llu", (unsigned long long)ctx->generated_at);
    fputs(",\"host\":{\"pid\":", out); fprintf(out, "%d", (int)getpid());
    fputs(",\"listen_access\":", out); probe_json_bool(out, ctx->listen_access);
    fputs(",\"post_access\":", out); probe_json_bool(out, ctx->post_access);
    fprintf(out, ",\"listen_created_mask\":%d,\"frontmost_pid\":%d,",
            ctx->listen_created_mask, ctx->frontmost_pid);
    fprintf(out, "\"target_pid\":%d,\"target_window_id\":%u,\"target_center\":[%.1f,%.1f],",
            ctx->target_pid, ctx->target_window_id, ctx->target_cx, ctx->target_cy);
    fprintf(out, "\"vhid_mouse_dev_id\":%lld,\"vhid_kbd_dev_id\":%lld,",
            (long long)ctx->vhid_mouse_dev_id, (long long)ctx->vhid_kbd_dev_id);
    fputs("\"bridge\":", out);
    probe_bridge_status_json(out, &ctx->bridge);
    fputs("}", out);

    fputs(",\"degraded\":{\"reasons\":[", out);
    int first = 1;
    for (int i = 1; i < GD_DEGRADED_REASON_COUNT; i++) {
        if (ctx->degraded.counts[i] == 0) continue;
        if (!first) fputc(',', out);
        probe_json_string(out, gd_degraded_reason_name((gd_degraded_reason)i));
        first = 0;
    }
    fputs("],\"counts\":{", out);
    first = 1;
    for (int i = 1; i < GD_DEGRADED_REASON_COUNT; i++) {
        if (ctx->degraded.counts[i] == 0) continue;
        if (!first) fputc(',', out);
        probe_json_string(out, gd_degraded_reason_name((gd_degraded_reason)i));
        fprintf(out, ":%llu", (unsigned long long)ctx->degraded.counts[i]);
        first = 0;
    }
    fputs("}}", out);

    fputs(",\"rows\":[", out);
    for (int i = 0; i < ctx->count; i++) {
        if (i) fputc(',', out);
        fputc('\n', out);
        fputs("  ", out);
        print_row_json(out, &ctx->rows[i]);
    }
    fputs("\n]}\n", out);
}
