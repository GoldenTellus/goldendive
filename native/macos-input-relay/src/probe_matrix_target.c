// SPDX-License-Identifier: MIT
// probe_matrix_target.c — spawn/attach disposable probe target window.

#include "probe_matrix_target.h"
#include "gd_probe_target.h"

#include <CoreGraphics/CoreGraphics.h>
#include <mach-o/dyld.h>
#include <signal.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

static long long json_ll(const char *line, const char *key, long long def) {
    char pat[64];
    snprintf(pat, sizeof(pat), "\"%s\":", key);
    const char *p = strstr(line, pat);
    if (!p) return def;
    p += strlen(pat);
    char *end = NULL;
    long long v = strtoll(p, &end, 10);
    return end == p ? def : v;
}

static int find_window_for_pid(pid_t pid, uint32_t *out_wid, double *x, double *y,
                               double *w, double *h) {
    CFArrayRef list = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly,
                                                 kCGNullWindowID);
    if (!list) return -1;
    int found = -1;
    CFIndex n = CFArrayGetCount(list);
    for (CFIndex i = 0; i < n; i++) {
        CFDictionaryRef d = (CFDictionaryRef)CFArrayGetValueAtIndex(list, i);
        int owner = 0, layer = -1;
        CFNumberRef r1 = (CFNumberRef)CFDictionaryGetValue(d, kCGWindowOwnerPID);
        CFNumberRef r2 = (CFNumberRef)CFDictionaryGetValue(d, kCGWindowLayer);
        if (r1) CFNumberGetValue(r1, kCFNumberIntType, &owner);
        if (r2) CFNumberGetValue(r2, kCFNumberIntType, &layer);
        if (owner != (int)pid || layer != 0) continue;
        CFDictionaryRef bd = (CFDictionaryRef)CFDictionaryGetValue(d, kCGWindowBounds);
        CGRect r = CGRectZero;
        if (!bd || !CGRectMakeWithDictionaryRepresentation(bd, &r)) continue;
        if (r.size.width < 20 || r.size.height < 20) continue;
        CFNumberRef wid = (CFNumberRef)CFDictionaryGetValue(d, kCGWindowNumber);
        int widVal = 0;
        if (wid) CFNumberGetValue(wid, kCFNumberIntType, &widVal);
        if (out_wid) *out_wid = (uint32_t)widVal;
        if (x) *x = r.origin.x;
        if (y) *y = r.origin.y;
        if (w) *w = r.size.width;
        if (h) *h = r.size.height;
        found = 0;
        break;
    }
    CFRelease(list);
    return found;
}

static void read_target_meta(matrix_ctx *ctx, pid_t pid) {
    for (int attempt = 0; attempt < 60; attempt++) {
        FILE *f = fopen(ctx->target_log, "r");
        if (f) {
            char line[512];
            while (fgets(line, sizeof(line), f)) {
                if (strstr(line, "\"type\":\"window\"")) {
                    ctx->target_window_id = (uint32_t)json_ll(line, "window_id", 0);
                    ctx->target_x = (double)json_ll(line, "x", 0);
                    ctx->target_y = (double)json_ll(line, "y", 0);
                    ctx->target_w = (double)json_ll(line, "w", 0);
                    ctx->target_h = (double)json_ll(line, "h", 0);
                    if (ctx->target_w > 0 && ctx->target_h > 0) {
                        ctx->target_cx = ctx->target_x + ctx->target_w * 0.5;
                        ctx->target_cy = ctx->target_y + ctx->target_h * 0.5;
                    }
                    fclose(f);
                    return;
                }
            }
            fclose(f);
        }
        usleep(50000);
    }
    // Fallback: discover through CGWindowList.
    if (find_window_for_pid(pid, &ctx->target_window_id, &ctx->target_x,
                            &ctx->target_y, &ctx->target_w, &ctx->target_h) == 0) {
        ctx->target_cx = ctx->target_x + ctx->target_w * 0.5;
        ctx->target_cy = ctx->target_y + ctx->target_h * 0.5;
    }
}

static int spawn_target(matrix_ctx *ctx) {
    char tmpl[512];
    const char *tmp = getenv("TMPDIR");
    if (!tmp || tmp[0] != '/') tmp = "/tmp";
    snprintf(tmpl, sizeof(tmpl), "%s/gd_probe_target_XXXXXX", tmp);
    int fd = mkstemp(tmpl);
    if (fd < 0) return -1;
    close(fd);
    snprintf(ctx->target_log, sizeof(ctx->target_log), "%s", tmpl);

    char exe[1024];
    uint32_t sz = sizeof(exe);
    if (_NSGetExecutablePath(exe, &sz) != 0) {
        unlink(tmpl);
        return -1;
    }
    pid_t pid = fork();
    if (pid < 0) {
        unlink(tmpl);
        return -1;
    }
    if (pid == 0) {
        char secs[16];
        snprintf(secs, sizeof(secs), "%d", 30);
        execl(exe, exe, "target", "--seconds", secs, "--log", tmpl,
              ctx->activate_target ? "--activate" : "--background", (char *)NULL);
        _exit(127);
    }
    ctx->target_child = pid;
    ctx->target_pid = (int)pid;
    read_target_meta(ctx, pid);
    if (ctx->target_window_id == 0) {
        find_window_for_pid(pid, &ctx->target_window_id, &ctx->target_x,
                            &ctx->target_y, &ctx->target_w, &ctx->target_h);
        if (ctx->target_w > 0) {
            ctx->target_cx = ctx->target_x + ctx->target_w * 0.5;
            ctx->target_cy = ctx->target_y + ctx->target_h * 0.5;
        }
    }
    return ctx->target_window_id != 0 ? 0 : -1;
}

int matrix_prepare_target(matrix_ctx *ctx) {
    if (ctx->spawn_target) {
        if (spawn_target(ctx) != 0) {
            ctx->target_child = 0;
            return -1;
        }
    }
    if (ctx->target_pid > 0 && ctx->target_window_id == 0) {
        if (find_window_for_pid((pid_t)ctx->target_pid, &ctx->target_window_id,
                                &ctx->target_x, &ctx->target_y,
                                &ctx->target_w, &ctx->target_h) == 0) {
            ctx->target_cx = ctx->target_x + ctx->target_w * 0.5;
            ctx->target_cy = ctx->target_y + ctx->target_h * 0.5;
        }
    }
    if (ctx->target_pid > 0 && ctx->target_cx == 0 && ctx->target_cy == 0) {
        ctx->target_cx = 400.0;
        ctx->target_cy = 400.0;
    }
    return ctx->target_pid > 0 ? 0 : -1;
}

void matrix_cleanup_target(matrix_ctx *ctx) {
    if (ctx->target_child > 0) {
        kill(ctx->target_child, SIGTERM);
        int status = 0;
        waitpid(ctx->target_child, &status, 0);
        ctx->target_child = 0;
    }
    if (ctx->target_log[0]) {
        unlink(ctx->target_log);
        ctx->target_log[0] = '\0';
    }
}
