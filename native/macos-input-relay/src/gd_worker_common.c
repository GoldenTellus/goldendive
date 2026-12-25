// SPDX-License-Identifier: MIT
// gd_worker_common.c — Shared worker engine setup/status/output helpers.

#include "gd_worker.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static void setup_cfg(const gd_worker_opts *o, gd_active_config *cfg,
                      int simulate) {
    gd_active_config_init(cfg);
    int maj = 14, min = 0;
    gd_runtime_os_version(&maj, &min);
    cfg->macos_major = maj;
    cfg->has_annotated_tap = 1;
    cfg->converge_sync =
        o->converge_sync >= 0 ? o->converge_sync : (simulate ? 1 : 0);
    cfg->warp_fallback = o->warp_fallback ? 1 : 0;
    cfg->warp_threshold_px = o->warp_threshold;
    if (simulate) {
        cfg->screen_recording_ready = 1;
        cfg->accessibility_ready = 1;
    }
}

static int add_whitelist(const gd_worker_opts *o, gd_active_engine *e,
                         char *err, size_t errcap) {
    if (o->whitelist_self) (void)gd_worker_add_self_whitelist(e);
    for (int i = 0; i < o->whitelist_count; i++) {
        gd_sender_identity id;
        if (gd_worker_parse_whitelist(o->whitelists[i], &id) != 0) {
            if (err && errcap) snprintf(err, errcap, "bad_whitelist_spec_%d", i);
            return -1;
        }
        if (gd_active_add_sender(e, &id) != 0) {
            if (err && errcap) snprintf(err, errcap, "whitelist_add_failed_%d", i);
            return -1;
        }
    }
    return 0;
}

int gd_worker_setup_engine(const gd_worker_opts *o, gd_active_engine *e,
                           gd_active_runtime *rt, gd_audit_log *audit,
                           int simulate, char *err, size_t errcap) {
    if (!o || !e || !rt) return -1;
    gd_active_config cfg;
    setup_cfg(o, &cfg, simulate);
    gd_active_engine_init(e, &cfg);
    if (o->generation > 0) {
        gd_active_set_generation(e, (uint64_t)o->generation);
    }
    if (add_whitelist(o, e, err, errcap) != 0) return -1;

    gd_active_runtime_init(rt, e, audit);
    gd_safety_policy pol;
    gd_safety_policy_init(&pol);
    if (o->no_safety) pol.enabled = 0;
    pol.require_confirmation = o->require_confirmation ? 1 : 0;
    pol.query = gd_active_runtime_safety_query;
    pol.user = rt;
    gd_active_set_safety_policy(e, &pol);

    if (simulate) {
        gd_safety_input sin;
        memset(&sin, 0, sizeof(sin));
        sin.available = 1;
        sin.action_confirmed = 1;
        if (o->simulate_safety) {
            if (gd_worker_parse_safety(o->simulate_safety, &sin) != 0) {
                if (err && errcap) snprintf(err, errcap, "bad_safety_spec");
                return -1;
            }
        }
        if (o->high_risk) {
            sin.high_risk = 1;
            if (!o->simulate_safety ||
                strstr(o->simulate_safety, "confirmed=") == NULL) {
                sin.action_confirmed = 0; // high-risk fails closed by default
            }
        }
        gd_active_runtime_set_sim_safety(rt, &sin);
        gd_active_set_window_context(e, o->foreground_pid,
                                     o->frontmost_window_id);
        gd_active_set_backend_ready(e, 1);
        gd_active_set_prereqs(e, 1, 1);
        if (o->cursor_xy_set) {
            gd_active_set_cursor(e, o->cursor_x, o->cursor_y, 1);
        }
    }
    return 0;
}

void gd_worker_write_result_json(FILE *out, const gd_active_event *ev,
                                 const gd_active_result *res) {
    if (!out || !ev || !res) return;
    fprintf(out,
            "{\"type\":\"%s\",\"type_id\":%d,\"tap_id\":%d,\"decision\":\"%s\","
            "\"reason\":\"%s\",\"safety\":\"%s\",\"consumed\":%s,"
            "\"normalized\":%s,\"force_locked\":%s,"
            "\"out\":{\"f41\":%lld,\"f42\":%lld,\"f45\":%lld,\"f87\":%lld,"
            "\"f7\":%lld}}",
            gd_event_type_name(ev->type), (int)ev->type, (int)ev->tap_id,
            gd_decision_name(res->decision), gd_shape_reason_name(res->reason),
            gd_safety_verdict_name(res->safety),
            res->consumed ? "true" : "false",
            res->normalized ? "true" : "false",
            res->force_locked ? "true" : "false",
            (long long)res->out_fields.f41, (long long)res->out_fields.f42,
            (long long)res->out_fields.f45, (long long)res->out_fields.f87,
            (long long)res->out_fields.f7);
}

void gd_worker_fill_status(gd_status_snapshot *s, const gd_worker_opts *o,
                           const gd_active_runtime *rt,
                           const gd_bridge_client *b,
                           const gd_audit_log *a,
                           const gd_active_taps *taps,
                           const char *control_socket, const char *mode,
                           const char *detail) {
    if (!s) return;
    gd_status_fill_defaults(s, rt, o && (o->dry_run || o->mock_bridge) ? NULL : b);
    s->mode = mode ? mode : "status";
    if (o) {
        s->dry_run = o->dry_run ? 1 : 0;
        s->simulate = rt && rt->simulate_mode ? 1 : 0;
        if (o->dry_run || o->mock_bridge) {
            snprintf(s->bridge_kind, sizeof(s->bridge_kind), "dry");
            snprintf(s->bridge_detail, sizeof(s->bridge_detail),
                     "%s", o->mock_bridge ? "mock_bridge" : "dry_run");
        }
    }
    if (taps) {
        s->taps_created_mask = gd_active_taps_created_mask(taps);
        s->taps_ready = gd_active_taps_complete(taps);
        s->rebuilds = gd_active_taps_rebuilds(taps);
        s->disabled_count = gd_active_taps_disabled_count(taps);
    }
    if (rt) {
        s->prereqs_ready = gd_active_prereqs_ready(rt->engine);
        if (rt->engine) {
            s->safety_require_confirmation =
                rt->engine->safety.require_confirmation ? 1 : 0;
        }
    } else if (o) {
        s->safety_require_confirmation = o->require_confirmation ? 1 : 0;
    }
    if (o) s->safety_high_risk = o->high_risk ? 1 : 0;
    if (a) {
        s->audit_enabled = a->enabled;
        s->audit_lines = a->lines_written;
        s->audit_dropped = a->dropped;
        snprintf(s->audit_path, sizeof(s->audit_path), "%s", a->path);
    }
    if (o && o->audit_path) {
        snprintf(s->audit_path, sizeof(s->audit_path), "%s", o->audit_path);
    }
    if (control_socket) {
        snprintf(s->control_socket, sizeof(s->control_socket), "%s",
                 control_socket);
    }
    if (detail) snprintf(s->detail, sizeof(s->detail), "%s", detail);
}

void gd_worker_default_audit_path(char *out, size_t cap, int uid) {
    if (!out || cap == 0) return;
    out[0] = '\0';
    const char *tmp = getenv("TMPDIR");
    if (!tmp || tmp[0] != '/') return;
    snprintf(out, cap, "%s/goldendive-input-relay-%d.jsonl", tmp, uid);
}
