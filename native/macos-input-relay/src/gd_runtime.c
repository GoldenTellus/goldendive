// SPDX-License-Identifier: MIT
// gd_runtime.c — Runtime event processing, context refresh and safety glue.

#include "gd_runtime.h"
#include "gd_sender_identity.h"

#include <stdio.h>
#include <string.h>

void gd_active_runtime_init(gd_active_runtime *rt, gd_active_engine *engine,
                            gd_audit_log *audit) {
    if (!rt) return;
    memset(rt, 0, sizeof(*rt));
    rt->engine = engine;
    rt->audit = audit;
    gd_ime_cache_init(&rt->ime_cache);
    snprintf(rt->tag, sizeof(rt->tag), "%s", "live");
}

void gd_active_runtime_set_sim_safety(gd_active_runtime *rt,
                                      const gd_safety_input *in) {
    if (!rt || !in) return;
    rt->simulate_mode = 1;
    rt->sim_safety = *in;
}

int gd_active_runtime_safety_query(void *user, gd_safety_input *out) {
    gd_active_runtime *rt = (gd_active_runtime *)user;
    if (!rt || !out) return -1;
    if (rt->simulate_mode) {
        *out = rt->sim_safety;
        return 0;
    }
    return gd_runtime_query_os_safety(rt, out);
}

gd_decision gd_active_runtime_process(gd_active_runtime *rt,
                                      gd_active_event *ev,
                                      const gd_bridge_sink *sink,
                                      gd_active_result *res,
                                      uint64_t now_usec) {
    if (!rt || !rt->engine || !ev || !res) return GD_DECIDE_PASS_UNTOUCHED;
    if (ev->timestamp_usec == 0) ev->timestamp_usec = now_usec;
    if (ev->f41 > 0 && !rt->simulate_mode) {
        if (!ev->is_ime_sender) {
            ev->is_ime_sender =
                gd_runtime_is_ime_sender((pid_t)ev->f41, &rt->ime_cache) ? 1 : 0;
        }
        if (!ev->sender_resolved) {
            gd_sender_identity id;
            if (gd_sender_identity_query((pid_t)ev->f41, &id) == 0) {
                ev->sender = id;
                ev->sender_resolved = 1;
            }
        }
    }
    gd_decision d =
        gd_active_process(rt->engine, ev, sink, res);
    if (rt->audit && rt->audit->enabled) {
        rt->audit_seq++;
        gd_audit_event(rt->audit, rt->audit_seq, ev, res, rt->tag);
    }
    return d;
}

void gd_active_runtime_refresh(gd_active_runtime *rt, uint64_t now_usec,
                               int force) {
    if (!rt || !rt->engine || rt->simulate_mode) return;
    if (!force && rt->last_context_usec != 0 &&
        now_usec < rt->last_context_usec + 250000ULL) {
        return;
    }
    int fg_pid = 0, fg_win = 0;
    if (gd_runtime_foreground_window(&fg_pid, &fg_win) == 0) {
        gd_active_set_window_context(rt->engine, fg_pid, fg_win);
    } else {
        gd_active_set_window_context(rt->engine, 0, 0);
    }
    int64_t mid = 0, kid = 0;
    int mk = 0, kk = 0;
    if (gd_runtime_query_vhid_ids(&mid, &kid, &mk, &kk) == 0 && (mk || kk)) {
        gd_dev_learn_set_vhid(&rt->engine->dev, kk ? kid : 0,
                              mk ? mid : 0);
    }
    gd_runtime_screen_permissions(&rt->listen_access, &rt->post_access,
                                  &rt->screen_capture_access, &rt->ax_trusted);
    gd_active_set_prereqs(rt->engine, rt->screen_capture_access,
                          rt->post_access);
    rt->last_context_usec = now_usec;
}

void gd_active_runtime_read_screen(gd_active_runtime *rt) {
    if (!rt) return;
    gd_runtime_os_version(&rt->macos_major, &rt->macos_minor);
    gd_runtime_screen_permissions(&rt->listen_access, &rt->post_access,
                                  &rt->screen_capture_access, &rt->ax_trusted);
}
