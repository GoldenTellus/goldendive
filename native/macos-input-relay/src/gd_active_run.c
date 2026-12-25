// SPDX-License-Identifier: MIT
// gd_active_run.c — Active relay run loop: ticks, health, control, heartbeats.

#include "gd_active_taps_internal.h"
#include "gd_event_tap.h"

#include <CoreFoundation/CoreFoundation.h>
#include <signal.h>
#include <string.h>
#include <time.h>

static volatile sig_atomic_t g_signal_stop = 0;

static void on_signal(int sig) {
    (void)sig;
    g_signal_stop = 1;
}

void gd_active_taps_request_stop(void) {
    g_signal_stop = 1;
}

static uint64_t now_usec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000ULL + (uint64_t)(ts.tv_nsec / 1000);
}

static int bridge_status_ok(const gd_bridge_sink *sink) {
    if (!sink || !sink->status) return 1;
    SDBridgeReply rep;
    memset(&rep, 0, sizeof(rep));
    int st = sink->status(sink->user, &rep);
    return st == 0 && rep.connected && rep.kbd_ready && rep.pointing_ready;
}

int gd_active_taps_run(gd_active_taps *taps, int duration_ms, int once,
                       gd_control_server *control,
                       const gd_control_ops *control_ops,
                       volatile int *external_stop, char *err, size_t errcap) {
    if (err && errcap) err[0] = '\0';
    if (!taps || !taps->engine || !taps->rt) {
        if (err && errcap) snprintf(err, errcap, "invalid_run_args");
        return -1;
    }
    gd_active_engine *e = taps->engine;
    gd_active_runtime *rt = taps->rt;
    const gd_bridge_sink *sink = taps->sink;

    g_signal_stop = 0;
    taps->stop = 0;
    struct sigaction sa;
    memset(&sa, 0, sizeof(sa));
    sa.sa_handler = on_signal;
    sigemptyset(&sa.sa_mask);
    struct sigaction old_int, old_term;
    sigaction(SIGINT, &sa, &old_int);
    sigaction(SIGTERM, &sa, &old_term);

    uint64_t now = now_usec();
    uint64_t end = duration_ms > 0 ? now + (uint64_t)duration_ms * 1000ULL : 0;
    taps->runloop = CFRunLoopGetCurrent();
    gd_active_taps_attach(taps);
    gd_active_runtime_refresh(rt, now, 1);

    uint64_t next_tick = now;
    uint64_t next_health = now;
    uint64_t next_context = now;
    uint64_t next_bridge = now + 5000000ULL;
    int suspended = 0;
    int rc = 0;

    for (;;) {
        if (g_signal_stop || taps->stop ||
            (external_stop && *external_stop)) {
            break;
        }
        if (end && now >= end) break;
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.008, false);
        now = now_usec();
        if (control && control_ops) {
            // Bounded single-connection poll; malformed/denied clients are
            // ignored without affecting relay health.
            (void)gd_control_server_poll(control, control_ops);
        }
        if (now >= next_tick) {
            gd_active_tick(e, sink, now);
            next_tick = now + 8000ULL;
        }
        if (now >= next_context) {
            gd_active_runtime_refresh(rt, now, 0);
            next_context = now + 250000ULL;
        }
        int prereqs = gd_active_prereqs_ready(e) && e->backend_ready &&
                      rt->listen_access;
        if (!prereqs && gd_active_taps_complete(taps)) {
            gd_active_taps_suspend(taps);
            suspended = 1;
            next_health = now + 1000000ULL;
        }
        if (prereqs && suspended && gd_tap_retry_due(&taps->retry, now)) {
            if (gd_active_taps_rebuild(taps) == 0) {
                suspended = 0;
            } else {
                gd_degraded_inc(&e->degraded, GD_DEGRADED_TAP_NOT_LISTENING);
            }
            next_health = now + 1000000ULL;
        }
        int ready = gd_active_taps_complete(taps) && prereqs;
        uint32_t interval_ms = gd_tap_health_interval_ms(ready, prereqs);
        if (now >= next_health) {
            if (prereqs && !gd_active_taps_complete(taps)) {
                if (gd_tap_retry_due(&taps->retry, now)) {
                    if (gd_active_taps_rebuild(taps) != 0) {
                        gd_degraded_inc(&e->degraded,
                                        GD_DEGRADED_TAP_NOT_LISTENING);
                    } else {
                        suspended = 0;
                    }
                }
            } else if (gd_active_taps_complete(taps)) {
                gd_active_taps_check_order(taps, now);
            }
            next_health = now + (uint64_t)interval_ms * 1000ULL;
        }
        if (now >= next_bridge) {
            int previously = e->backend_ready;
            int ok = bridge_status_ok(sink);
            if (ok) {
                if (!previously) gd_active_set_backend_ready(e, 1);
            } else if (previously) {
                gd_active_backend_failed(e, now);
            }
            next_bridge = now + 5000000ULL;
        }
        if (once) break;
    }
    sigaction(SIGINT, &old_int, NULL);
    sigaction(SIGTERM, &old_term, NULL);
    (void)err;
    (void)errcap;
    return rc;
}
