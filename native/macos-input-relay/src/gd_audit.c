// SPDX-License-Identifier: MIT
// gd_audit.c — Bounded 0600 JSONL audit log (no text/password/token/key chars).

#include "gd_audit.h"
#include "gd_input_filter.h"

#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int json_escape(char *dst, size_t cap, const char *src) {
    if (!dst || cap == 0) return -1;
    size_t o = 0;
    if (!src) src = "";
    for (const unsigned char *p = (const unsigned char *)src; *p; p++) {
        if (o + 7 >= cap) break;
        if (*p == '"' || *p == '\\') {
            dst[o++] = '\\';
            dst[o++] = (char)*p;
        } else if (*p < 0x20) {
            o += (size_t)snprintf(dst + o, cap - o, "\\u%04x", *p);
        } else {
            dst[o++] = (char)*p;
        }
    }
    dst[o] = '\0';
    return (int)o;
}

int gd_audit_open(gd_audit_log *a, const char *path, uint64_t max_bytes) {
    if (!a) return -1;
    memset(a, 0, sizeof(*a));
    a->fd = -1;
    if (!path || path[0] == '\0') {
        snprintf(a->detail, sizeof(a->detail), "no_audit_path");
        return -1;
    }
    if (strlen(path) >= sizeof(a->path)) {
        snprintf(a->detail, sizeof(a->detail), "audit_path_too_long");
        return -1;
    }
    snprintf(a->path, sizeof(a->path), "%s", path);
    int fd = open(path, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC | O_NOFOLLOW,
                  0600);
    if (fd < 0) {
        snprintf(a->detail, sizeof(a->detail), "open_failed_errno_%d", errno);
        return -1;
    }
    struct stat st;
    if (fstat(fd, &st) != 0 || !S_ISREG(st.st_mode) || st.st_nlink != 1 ||
        (st.st_mode & 0077) != 0 ||
        (st.st_uid != 0 && st.st_uid != geteuid())) {
        close(fd);
        snprintf(a->detail, sizeof(a->detail), "audit_file_validation_failed");
        return -1;
    }
    if (max_bytes == 0) max_bytes = GD_AUDIT_DEFAULT_MAX_BYTES;
    a->fd = fd;
    a->enabled = 1;
    a->max_bytes = max_bytes;
    a->bytes_written = (uint64_t)st.st_size;
    return 0;
}

void gd_audit_close(gd_audit_log *a) {
    if (!a) return;
    if (a->fd >= 0) close(a->fd);
    a->fd = -1;
    a->enabled = 0;
}

static int write_all(int fd, const char *buf, size_t len) {
    size_t sent = 0;
    while (sent < len) {
        ssize_t n = write(fd, buf + sent, len - sent);
        if (n < 0) {
            if (errno == EINTR) continue;
            return -1;
        }
        if (n == 0) return -1;
        sent += (size_t)n;
    }
    return 0;
}

int gd_audit_event(gd_audit_log *a, uint64_t seq, const gd_active_event *ev,
                   const gd_active_result *res, const char *tag) {
    if (!a || !a->enabled || a->fd < 0 || !ev || !res) {
        if (a) a->dropped++;
        return -1;
    }
    char tbuf[64];
    json_escape(tbuf, sizeof(tbuf), tag ? tag : "");
    char line[GD_AUDIT_LINE_MAX];
    // Deliberately omits keycode/hid usage, Unicode text, coordinates and any
    // token material; only metadata/field numbers and classification reasons.
    int n = snprintf(
        line, sizeof(line),
        "{\"ts_usec\":%llu,\"seq\":%llu,\"event_type\":%d,"
        "\"event_name\":\"%s\",\"tap_id\":%d,\"decision\":\"%s\","
        "\"reason\":\"%s\",\"safety\":\"%s\",\"consumed\":%s,"
        "\"force_locked\":%s,\"f40\":%lld,\"f41\":%lld,\"f42\":%lld,"
        "\"f45\":%lld,\"f87\":%lld,\"gen\":%llu,\"tag\":\"%s\"}\n",
        (unsigned long long)ev->timestamp_usec, (unsigned long long)seq,
        (int)ev->type, gd_event_type_name(ev->type), (int)ev->tap_id,
        gd_decision_name(res->decision), gd_shape_reason_name(res->reason),
        gd_safety_verdict_name(res->safety), res->consumed ? "true" : "false",
        res->force_locked ? "true" : "false", (long long)ev->f40,
        (long long)ev->f41, (long long)ev->f42, (long long)ev->f45,
        (long long)ev->f87, (unsigned long long)ev->generation, tbuf);
    if (n <= 0 || (size_t)n >= sizeof(line)) {
        a->dropped++;
        return -1;
    }
    if (a->bytes_written + (uint64_t)n > a->max_bytes) {
        a->dropped++;
        return -1;
    }
    if (write_all(a->fd, line, (size_t)n) != 0) {
        a->dropped++;
        return -1;
    }
    a->bytes_written += (uint64_t)n;
    a->lines_written++;
    return 0;
}
