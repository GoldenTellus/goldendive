// SPDX-License-Identifier: MIT
// probe_observe.c — `macos-input-probe taps` listen-only observer.

#include "probe_common.h"
#include "gd_event_tap.h"
#include "gd_input_filter.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    gd_listen_taps *taps;
    int as_json;
    long long max_events;
    long long count;
} observe_ctx;

static const char *tap_name(int32_t id) {
    switch (id) {
        case 1: return "HID";
        case 2: return "Session";
        case 3: return "Annotated";
        default: return "Other";
    }
}

static void on_event(const gd_listen_event *ev, void *user) {
    observe_ctx *ctx = (observe_ctx *)user;
    ctx->count++;
    if (ctx->as_json) {
        fputs("{\"kind\":\"event\"", stdout);
        fprintf(stdout, ",\"seq\":%llu,\"ts_usec\":%llu",
                (unsigned long long)ev->seq,
                (unsigned long long)ev->timestamp_usec);
        fputs(",\"tap\":", stdout);
        probe_json_string(stdout, tap_name(ev->tap_id));
        fprintf(stdout, ",\"tap_id\":%d,\"type\":%d,\"type_name\":", ev->tap_id, ev->type);
        probe_json_string(stdout, gd_event_type_name(ev->type));
        fprintf(stdout, ",\"source_state\":%d,\"source_state_name\":", ev->source_state);
        probe_json_string(stdout, gd_source_state_name(ev->f45));
        fprintf(stdout,
                ",\"f7\":%lld,\"f40\":%lld,\"f41\":%lld,\"f42\":%lld,"
                "\"f45\":%lld,\"f51\":%lld,\"f87\":%lld,\"f91\":%lld,\"f92\":%lld,"
                "\"f101\":%lld,\"keycode\":%u,\"hid_usage\":%u,\"x\":%.2f,\"y\":%.2f,"
                "\"scroll_dy\":%lld,\"scroll_dx\":%lld}\n",
                (long long)ev->f7, (long long)ev->f40, (long long)ev->f41,
                (long long)ev->f42, (long long)ev->f45, (long long)ev->f51,
                (long long)ev->f87, (long long)ev->f91, (long long)ev->f92,
                (long long)ev->f101, (unsigned)ev->keycode, (unsigned)ev->hid_usage,
                ev->x, ev->y, (long long)ev->scroll_dy, (long long)ev->scroll_dx);
    } else {
        printf("[%s] %s source_state=%d(%s) f40=%lld f41=%lld f42=0x%llx f45=%lld "
               "f51=%lld f87=0x%llx f91=%lld f92=%lld f7=%lld keycode=%u usage=0x%02x "
               "xy=(%.1f,%.1f) scroll=(%lld,%lld)\n",
               tap_name(ev->tap_id), gd_event_type_name(ev->type),
               ev->source_state, gd_source_state_name(ev->f45),
               (long long)ev->f40, (long long)ev->f41,
               (unsigned long long)ev->f42, (long long)ev->f45,
               (long long)ev->f51, (unsigned long long)ev->f87,
               (long long)ev->f91, (long long)ev->f92, (long long)ev->f7,
               (unsigned)ev->keycode, (unsigned)ev->hid_usage,
               ev->x, ev->y, (long long)ev->scroll_dy, (long long)ev->scroll_dx);
    }
    fflush(stdout);
    if (ctx->max_events > 0 && ctx->count >= ctx->max_events && ctx->taps) {
        gd_listen_taps_stop(ctx->taps);
    }
}

static unsigned parse_points(const char *s) {
    if (!s || !s[0]) return GD_LISTEN_ALL;
    unsigned mask = 0;
    if (strstr(s, "hid")) mask |= GD_LISTEN_HID;
    if (strstr(s, "session")) mask |= GD_LISTEN_SESSION;
    if (strstr(s, "annotated")) mask |= GD_LISTEN_ANNOTATED;
    return mask ? mask : GD_LISTEN_ALL;
}

int probe_cmd_taps(int argc, char **argv) {
    int as_json = probe_flag(argc, argv, "--json");
    int duration_ms = (int)probe_arg_ll(argc, argv, "--duration-ms", 1000);
    if (duration_ms < 10) duration_ms = 10;
    if (duration_ms > 60000) duration_ms = 60000;
    unsigned points = parse_points(probe_arg(argc, argv, "--points"));
    observe_ctx ctx;
    memset(&ctx, 0, sizeof(ctx));
    ctx.as_json = as_json;
    ctx.max_events = probe_arg_ll(argc, argv, "--max-events", 0);

    gd_listen_taps *taps = NULL;
    unsigned created = 0;
    char err[256];
    int rc = gd_listen_taps_create(points, on_event, &ctx, &taps, &created,
                                   err, sizeof(err));
    ctx.taps = taps;
    if (rc != 0) {
        if (as_json) {
            printf("{\"kind\":\"summary\",\"ok\":false,\"requested_mask\":%u,"
                   "\"created_mask\":0,\"listen_access\":%d,\"post_access\":%d,"
                   "\"duration_ms\":%d,\"events\":0,\"disabled_count\":0,"
                   "\"error\":%s}\n",
                   points, gd_listen_access_preflight(), gd_post_access_preflight(),
                   duration_ms, err[0] ? err : "\"tap_create_failed\"");
        } else {
            fprintf(stderr, "tap create failed: %s\n", err[0] ? err : "unknown");
        }
        return 1;
    }
    gd_listen_taps_run(taps, duration_ms);
    uint64_t disabled = gd_listen_taps_disabled_count(taps);
    gd_listen_taps_destroy(taps);

    if (as_json) {
        printf("{\"kind\":\"summary\",\"ok\":true,\"requested_mask\":%u,"
               "\"created_mask\":%u,\"listen_access\":%d,\"post_access\":%d,"
               "\"duration_ms\":%d,\"events\":%lld,\"disabled_count\":%llu",
               points, created, gd_listen_access_preflight(),
               gd_post_access_preflight(), duration_ms, ctx.count,
               (unsigned long long)disabled);
        if (err[0]) {
            fputs(",\"warning\":", stdout);
            probe_json_string(stdout, err);
        }
        fputs("}\n", stdout);
    } else {
        printf("summary created=%u/%u events=%lld disabled=%llu\n",
               created, points, ctx.count, (unsigned long long)disabled);
    }
    return 0;
}
