// SPDX-License-Identifier: MIT
// gd_status.c — Bounded JSON status/counters serialization (no secrets).

#include "gd_status.h"
#include "gd_compat.h"

#include <string.h>

static void json_str(FILE *out, const char *s) {
    if (!s) {
        fputs("null", out);
        return;
    }
    fputc('"', out);
    for (const unsigned char *p = (const unsigned char *)s; *p; p++) {
        if (*p == '"' || *p == '\\') {
            fputc('\\', out);
            fputc((char)*p, out);
        } else if (*p < 0x20) {
            fprintf(out, "\\u%04x", *p);
        } else {
            fputc((char)*p, out);
        }
    }
    fputc('"', out);
}

static void json_bool(FILE *out, int v) {
    fputs(v ? "true" : "false", out);
}

void gd_status_fill_defaults(gd_status_snapshot *s,
                             const gd_active_runtime *rt,
                             const gd_bridge_client *b) {
    if (!s) return;
    memset(s, 0, sizeof(*s));
    s->mode = "status";
    if (rt) {
        s->listen_access = rt->listen_access;
        s->post_access = rt->post_access;
        s->screen_capture_access = rt->screen_capture_access;
        s->ax_trusted = rt->ax_trusted;
        s->macos_major = rt->macos_major;
        s->macos_minor = rt->macos_minor;
        s->simulate = rt->simulate_mode;
    }
    if (b) {
        s->bridge_ready = gd_bridge_client_ready(b);
        s->bridge_connected = b->connected;
        s->kbd_ready = b->kbd_ready;
        s->pointing_ready = b->pointing_ready;
        s->driver_activated = b->driver_activated;
        s->driver_connected = b->driver_connected;
        s->version_mismatch = b->version_mismatch;
        s->bridge_pid = b->bridge_pid;
        s->reports_sent = b->reports_sent;
        s->reports_failed = b->reports_failed;
        snprintf(s->bridge_detail, sizeof(s->bridge_detail), "%s", b->detail);
        snprintf(s->bridge_kind, sizeof(s->bridge_kind), "vhid");
    } else {
        snprintf(s->bridge_kind, sizeof(s->bridge_kind), "none");
        snprintf(s->bridge_detail, sizeof(s->bridge_detail), "not_configured");
    }
}

static void write_degraged(FILE *out, const gd_degraded_state *dg) {
    fputc('{', out);
    int first = 1;
    for (int i = 1; i < GD_DEGRADED_REASON_COUNT; i++) {
        if (dg->counts[i] == 0) continue;
        if (!first) fputc(',', out);
        first = 0;
        json_str(out, gd_degraded_reason_name((gd_degraded_reason)i));
        fprintf(out, ":%llu", (unsigned long long)dg->counts[i]);
    }
    fputc('}', out);
}

static void write_counters(FILE *out, const gd_active_counters *c) {
    fprintf(
        out,
        "{\"events\":%llu,\"relayed\":%llu,\"passed\":%llu,\"consumed\":%llu,"
        "\"relay_reports\":%llu,\"relay_kbd\":%llu,\"relay_pointing\":%llu,"
        "\"relay_scroll\":%llu,\"resets\":%llu,\"resets_overflow\":%llu,"
        "\"resets_takeover\":%llu,\"resets_offline\":%llu,"
        "\"resets_recovery\":%llu,\"resets_exit\":%llu,"
        "\"watchdog_mouse_releases\":%llu,\"watchdog_kbd_releases\":%llu,"
        "\"f42_stamps\":%llu,\"f42_strips\":%llu,\"force_locks\":%llu,"
        "\"force_lock_denials\":%llu,\"safety_denials\":%llu,"
        "\"sender_rejections\":%llu,\"shape_rejections\":%llu,"
        "\"ime_bypass\":%llu,\"sysdef_passthrough\":%llu,"
        "\"tap_retired\":%llu,\"warp_fallbacks\":%llu,\"cursor_steps\":%llu,"
        "\"moves_coalesced\":%llu,\"evicted_moves\":%llu,"
        "\"dropped_moves\":%llu,\"scroll_deferred\":%llu,"
        "\"bridge_failures\":%llu,\"helper_noop\":%llu}",
        (unsigned long long)c->events, (unsigned long long)c->relayed,
        (unsigned long long)c->passed, (unsigned long long)c->consumed,
        (unsigned long long)c->relay_reports,
        (unsigned long long)c->relay_kbd,
        (unsigned long long)c->relay_pointing,
        (unsigned long long)c->relay_scroll, (unsigned long long)c->resets,
        (unsigned long long)c->resets_overflow,
        (unsigned long long)c->resets_takeover,
        (unsigned long long)c->resets_offline,
        (unsigned long long)c->resets_recovery,
        (unsigned long long)c->resets_exit,
        (unsigned long long)c->watchdog_mouse_releases,
        (unsigned long long)c->watchdog_kbd_releases,
        (unsigned long long)c->f42_stamps,
        (unsigned long long)c->f42_strips, (unsigned long long)c->force_locks,
        (unsigned long long)c->force_lock_denials,
        (unsigned long long)c->safety_denials,
        (unsigned long long)c->sender_rejections,
        (unsigned long long)c->shape_rejections,
        (unsigned long long)c->ime_bypass,
        (unsigned long long)c->sysdef_passthrough,
        (unsigned long long)c->tap_retired,
        (unsigned long long)c->warp_fallbacks,
        (unsigned long long)c->cursor_steps,
        (unsigned long long)c->moves_coalesced,
        (unsigned long long)c->evicted_moves,
        (unsigned long long)c->dropped_moves,
        (unsigned long long)c->scroll_deferred,
        (unsigned long long)c->bridge_failures,
        (unsigned long long)c->helper_noop);
}

void gd_status_write_json(FILE *out, const gd_status_snapshot *s,
                          const gd_active_engine *e) {
    if (!out || !s) return;
    fprintf(out, "{\"schema\":\"goldendive.input-relay.status.v1\",\"ok\":true,");
    fputs("\"mode\":", out);
    json_str(out, s->mode);
    fputs(",\"dry_run\":", out);
    json_bool(out, s->dry_run);
    fputs(",\"simulate\":", out);
    json_bool(out, s->simulate);
    fputs(",\"preflight\":{", out);
    fputs("\"listen\":", out);
    json_bool(out, s->listen_access);
    fputs(",\"post\":", out);
    json_bool(out, s->post_access);
    fputs(",\"screen_recording\":", out);
    json_bool(out, s->screen_capture_access);
    fputs(",\"ax_trusted\":", out);
    json_bool(out, s->ax_trusted);
    fprintf(out, "},\"macos\":{\"major\":%d,\"minor\":%d,\"sls_capture_opts\":%u,"
                 "\"sysdef_excluded_from_annotated\":%d}",
            s->macos_major, s->macos_minor,
            gd_sls_window_capture_options(s->macos_major, s->macos_minor),
            gd_sysdef_excluded_from_annotated(s->macos_major));
    fputs(",\"bridge\":{\"kind\":", out);
    json_str(out, s->bridge_kind);
    fputs(",\"ready\":", out);
    json_bool(out, s->bridge_ready);
    fputs(",\"connected\":", out);
    json_bool(out, s->bridge_connected);
    fputs(",\"kbd_ready\":", out);
    json_bool(out, s->kbd_ready);
    fputs(",\"pointing_ready\":", out);
    json_bool(out, s->pointing_ready);
    fputs(",\"driver_activated\":", out);
    json_bool(out, s->driver_activated);
    fputs(",\"driver_connected\":", out);
    json_bool(out, s->driver_connected);
    fputs(",\"version_mismatch\":", out);
    json_bool(out, s->version_mismatch);
    fprintf(out, ",\"bridge_pid\":%d,\"reports_sent\":%llu,"
                 "\"reports_failed\":%llu,\"detail\":",
            s->bridge_pid, (unsigned long long)s->reports_sent,
            (unsigned long long)s->reports_failed);
    json_str(out, s->bridge_detail);
    fputs("},\"taps\":{", out);
    fprintf(out, "\"created_mask\":%u,", s->taps_created_mask);
    fputs("\"complete\":", out);
    json_bool(out, s->taps_ready);
    fputs(",\"prereqs_ready\":", out);
    json_bool(out, s->prereqs_ready);
    fprintf(out, ",\"rebuilds\":%d,\"disabled_count\":%llu}",
            s->rebuilds, (unsigned long long)s->disabled_count);
    if (e) {
        fputs(",\"engine\":{\"backend_ready\":", out);
        json_bool(out, e->backend_ready);
        fputs(",\"force_lock\":{\"state\":", out);
        json_str(out, gd_force_state_name(e->force_lock.state));
        fputs(",\"reason\":", out);
        json_str(out, gd_force_reason_name(e->force_lock.reason));
        fprintf(out, "},\"queue\":{\"count\":%d,\"epoch\":%llu},",
                gd_relay_count(&e->queue),
                (unsigned long long)gd_relay_epoch(&e->queue));
        fputs("\"degraded\":", out);
        write_degraged(out, &e->degraded);
        fputs(",\"safety\":{\"enabled\":", out);
        json_bool(out, e->safety.enabled);
        fputs(",\"fail_closed\":", out);
        json_bool(out, e->safety.fail_closed);
        fputs(",\"require_confirmation\":", out);
        json_bool(out, s->safety_require_confirmation);
        fputs(",\"high_risk\":", out);
        json_bool(out, s->safety_high_risk);
        fputs(",\"confirmation_pending\":", out);
        json_bool(out, s->safety_confirmation_pending);
        fprintf(out, ",\"confirmation_remaining_ms\":%llu,\"last\":",
                (unsigned long long)s->safety_confirmation_remaining_ms);
        json_str(out, gd_safety_verdict_name(e->last_safety_verdict));
        fprintf(out, "},\"cursor\":{\"x\":%.2f,\"y\":%.2f,\"pending\":%d},",
                e->cursor_x, e->cursor_y, e->cursor_pending);
        fputs("\"counters\":", out);
        write_counters(out, &e->counters);
        fputc('}', out);
    }
    fputs(",\"audit\":{\"enabled\":", out);
    json_bool(out, s->audit_enabled);
    fputs(",\"path\":", out);
    json_str(out, s->audit_path);
    fprintf(out, ",\"lines\":%llu,\"dropped\":%llu}",
            (unsigned long long)s->audit_lines,
            (unsigned long long)s->audit_dropped);
    fputs(",\"control\":{\"socket\":", out);
    json_str(out, s->control_socket);
    fputs("},\"detail\":", out);
    json_str(out, s->detail);
    fputc('}', out);
}
