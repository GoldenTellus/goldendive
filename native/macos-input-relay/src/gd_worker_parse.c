// SPDX-License-Identifier: MIT
// gd_worker_parse.c — Worker CLI + simulate/whitelist/safety spec parsing.

#include "gd_worker.h"
#include "gd_input_filter.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

void gd_worker_opts_init(gd_worker_opts *o) {
    if (!o) return;
    memset(o, 0, sizeof(*o));
    o->duration_ms = 0;
    o->audit_max_bytes = GD_AUDIT_DEFAULT_MAX_BYTES;
    o->converge_sync = -1;
    o->warp_fallback = 1;
    o->warp_threshold = GD_CURSOR_WARP_FALLBACK_PX;
    o->generation = 1;
    o->whitelist_self = 1;
}

void gd_worker_usage(void) {
    fputs(
        "macos-input-relay-worker — active goldendive input relay worker\n"
        "\n"
        "Usage:\n"
        "  macos-input-relay-worker --status [--json] [--manifest PATH] [--allow-same-uid]\n"
        "  macos-input-relay-worker --run [--dry-run|--mock-bridge] [--once]\n"
        "      [--duration-ms N] [--json] [--audit PATH] [--control-socket PATH]\n"
        "      [--manifest PATH] [--endpoint-file PATH] [--token-file PATH]\n"
        "      [--allow-same-uid] [--whitelist SPEC]... [--whitelist-self]\n"
        "      [--simulate EVENT]... [--simulate-safety SPEC]\n"
        "      [--allow-simulate-inject] [--no-safety] [--require-confirmation]\n"
        "      [--high-risk] [--no-taps]\n"
        "      [--foreground-pid PID] [--front-most-window WID]\n"
        "      [--cursor-x X] [--cursor-y Y] [--converge-sync|--async-cursor]\n"
        "      [--no-warp] [--warp-threshold PX] [--generation N]\n"
        "\n"
        "Safety: default passthrough unless sender identity is whitelisted and the\n"
        "event shape is eligible; --run only consumes input after SR+AX+VHID ready.\n"
        "Control: status|disarm|resume|reset|quit|high-risk on|off|\n"
        "require-confirmation on|off|confirm (one-shot 3s confirmation).\n"
        "--high-risk marks whitelisted relay candidates high-risk (fail-closed until\n"
        "confirmed). --no-taps runs the live control/audit loop without creating\n"
        "any event taps (diagnostics/tests only).\n"
        "Privacy: only keycodes/use codes/field numbers are logged; never text,\n"
        "passwords or bridge tokens.\n",
        stdout);
}

static const char *value_of(int argc, char **argv, int *i, const char *name,
                            int *matched, int *err) {
    size_t n = strlen(name);
    const char *a = argv[*i];
    if (strcmp(a, name) == 0) {
        *matched = 1;
        if (*i + 1 >= argc) {
            *err = 1;
            return NULL;
        }
        (*i)++;
        return argv[*i];
    }
    if (strncmp(a, name, n) == 0 && a[n] == '=') {
        *matched = 1;
        return a + n + 1;
    }
    return NULL;
}

static int is_flag(int argc, char **argv, int *i, const char *name) {
    (void)argc;
    return strcmp(argv[*i], name) == 0;
}

static long long parse_ll(const char *s, int *ok) {
    *ok = 0;
    if (!s || !*s) return 0;
    char *end = NULL;
    long long v = strtoll(s, &end, 0);
    if (!end || *end != '\0') return 0;
    *ok = 1;
    return v;
}

static double parse_double(const char *s, int *ok) {
    *ok = 0;
    if (!s || !*s) return 0;
    char *end = NULL;
    double v = strtod(s, &end);
    if (!end || *end != '\0') return 0;
    *ok = 1;
    return v;
}

int gd_worker_parse_args(int argc, char **argv, gd_worker_opts *o, char *err,
                         size_t errcap) {
    if (!o) return -1;
    gd_worker_opts_init(o);
    if (err && errcap) err[0] = '\0';
    for (int i = 1; i < argc; i++) {
        const char *a = argv[i];
        int matched = 0, perr = 0;
        const char *v = NULL;
        if (is_flag(argc, argv, &i, "--help") || is_flag(argc, argv, &i, "-h")) {
            o->status_mode = 2; // help sentinel
            return 0;
        }
        if (is_flag(argc, argv, &i, "--status")) { o->status_mode = 1; continue; }
        if (is_flag(argc, argv, &i, "--run")) { o->run_mode = 1; continue; }
        if (is_flag(argc, argv, &i, "--dry-run")) { o->dry_run = 1; continue; }
        if (is_flag(argc, argv, &i, "--once")) { o->once = 1; continue; }
        if (is_flag(argc, argv, &i, "--json")) { o->json = 1; continue; }
        if (is_flag(argc, argv, &i, "--mock-bridge")) { o->mock_bridge = 1; continue; }
        if (is_flag(argc, argv, &i, "--allow-same-uid")) { o->allow_same_uid = 1; continue; }
        if (is_flag(argc, argv, &i, "--allow-simulate-inject")) { o->allow_simulate_inject = 1; continue; }
        if (is_flag(argc, argv, &i, "--whitelist-self")) { o->whitelist_self = 1; continue; }
        if (is_flag(argc, argv, &i, "--no-whitelist-self")) { o->whitelist_self = 0; continue; }
        if (is_flag(argc, argv, &i, "--no-audit")) { o->no_audit = 1; continue; }
        if (is_flag(argc, argv, &i, "--no-control")) { o->no_control = 1; continue; }
        if (is_flag(argc, argv, &i, "--no-safety")) { o->no_safety = 1; continue; }
        if (is_flag(argc, argv, &i, "--require-confirmation")) { o->require_confirmation = 1; continue; }
        if (is_flag(argc, argv, &i, "--high-risk")) { o->high_risk = 1; continue; }
        if (is_flag(argc, argv, &i, "--no-taps")) { o->no_taps = 1; continue; }
        if (is_flag(argc, argv, &i, "--converge-sync")) { o->converge_sync = 1; continue; }
        if (is_flag(argc, argv, &i, "--async-cursor")) { o->converge_sync = 0; continue; }
        if (is_flag(argc, argv, &i, "--no-warp")) { o->warp_fallback = 0; continue; }
        if (is_flag(argc, argv, &i, "--no-force-lock")) { continue; }
        v = value_of(argc, argv, &i, "--duration-ms", &matched, &perr);
        if (matched) {
            int ok = 0; long long x = parse_ll(v, &ok);
            if (perr || !ok || x < 0) goto bad;
            o->duration_ms = (int)x; continue;
        }
        v = value_of(argc, argv, &i, "--manifest", &matched, &perr);
        if (matched) { o->manifest = v; if (perr) goto bad; continue; }
        v = value_of(argc, argv, &i, "--endpoint-file", &matched, &perr);
        if (matched) { o->endpoint_file = v; if (perr) goto bad; continue; }
        v = value_of(argc, argv, &i, "--token-file", &matched, &perr);
        if (matched) { o->token_file = v; if (perr) goto bad; continue; }
        v = value_of(argc, argv, &i, "--audit", &matched, &perr);
        if (matched) { o->audit_path = v; if (perr) goto bad; continue; }
        v = value_of(argc, argv, &i, "--audit-max-bytes", &matched, &perr);
        if (matched) {
            int ok = 0; long long x = parse_ll(v, &ok);
            if (perr || !ok || x <= 0) goto bad;
            o->audit_max_bytes = (uint64_t)x; continue;
        }
        v = value_of(argc, argv, &i, "--control-socket", &matched, &perr);
        if (matched) { o->control_socket = v; if (perr) goto bad; continue; }
        v = value_of(argc, argv, &i, "--whitelist", &matched, &perr);
        if (matched) {
            if (perr || o->whitelist_count >= GD_WORKER_MAX_WHITELIST) goto bad;
            o->whitelists[o->whitelist_count++] = v; continue;
        }
        v = value_of(argc, argv, &i, "--simulate", &matched, &perr);
        if (matched) {
            if (perr || o->simulate_count >= GD_WORKER_MAX_EVENTS) goto bad;
            o->simulates[o->simulate_count++] = v; continue;
        }
        v = value_of(argc, argv, &i, "--simulate-safety", &matched, &perr);
        if (matched) { o->simulate_safety = v; if (perr) goto bad; continue; }
        v = value_of(argc, argv, &i, "--event-time-usec", &matched, &perr);
        if (matched) {
            int ok = 0; long long x = parse_ll(v, &ok);
            if (perr || !ok || x < 0) goto bad;
            o->event_time_usec = (uint64_t)x; continue;
        }
        v = value_of(argc, argv, &i, "--generation", &matched, &perr);
        if (matched) {
            int ok = 0; long long x = parse_ll(v, &ok);
            if (perr || !ok || x <= 0) goto bad;
            o->generation = (int)x; continue;
        }
        v = value_of(argc, argv, &i, "--foreground-pid", &matched, &perr);
        if (matched) {
            int ok = 0; long long x = parse_ll(v, &ok);
            if (perr || !ok) goto bad;
            o->foreground_pid = (int)x; continue;
        }
        v = value_of(argc, argv, &i, "--front-most-window", &matched, &perr);
        if (matched) {
            int ok = 0; long long x = parse_ll(v, &ok);
            if (perr || !ok) goto bad;
            o->frontmost_window_id = (int)x; continue;
        }
        v = value_of(argc, argv, &i, "--cursor-x", &matched, &perr);
        if (matched) {
            int ok = 0; double x = parse_double(v, &ok);
            if (perr || !ok) goto bad;
            o->cursor_x = x; o->cursor_xy_set = 1; continue;
        }
        v = value_of(argc, argv, &i, "--cursor-y", &matched, &perr);
        if (matched) {
            int ok = 0; double x = parse_double(v, &ok);
            if (perr || !ok) goto bad;
            o->cursor_y = x; o->cursor_xy_set = 1; continue;
        }
        v = value_of(argc, argv, &i, "--warp-threshold", &matched, &perr);
        if (matched) {
            int ok = 0; double x = parse_double(v, &ok);
            if (perr || !ok || x <= 0) goto bad;
            o->warp_threshold = x; continue;
        }
        if (err && errcap) snprintf(err, errcap, "unknown_option:%s", a);
        return -1;
        bad:
        if (err && errcap) snprintf(err, errcap, "bad_value:%s", a);
        return -1;
    }
    if (!o->status_mode && !o->run_mode && !o->dry_run) o->status_mode = 1;
    if (o->dry_run && !o->status_mode) o->run_mode = 1;
    return 0;
}
