// SPDX-License-Identifier: MIT
// log.c — owner-only log file writer, clocks, UUIDs, and default log paths.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/bridge/SkyProHIDBridge.c.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "bridge.h"

#include <fcntl.h>
#include <libgen.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>

char gLogPath[512];

void blog(const char *fmt, ...) {
    char buf[1024];
    struct timeval tv;
    gettimeofday(&tv, NULL);
    int prefixLen = snprintf(buf, sizeof(buf) - 2, "[%ld.%03d pid=%d] ",
                             (long)tv.tv_sec, (int)(tv.tv_usec / 1000), (int)getpid());
    if (prefixLen < 0) return;
    size_t pos = (size_t)prefixLen;
    if (pos >= sizeof(buf) - 2) {
        pos = sizeof(buf) - 2;
    } else {
        va_list ap;
        va_start(ap, fmt);
        int msgLen = vsnprintf(buf + pos, sizeof(buf) - 1 - pos, fmt, ap);
        va_end(ap);
        if (msgLen < 0) return;
        if ((size_t)msgLen >= sizeof(buf) - 1 - pos) {
            pos = sizeof(buf) - 2;
        } else {
            pos += (size_t)msgLen;
        }
    }
    buf[pos++] = '\n';
    buf[pos] = '\0';

    if (gLogPath[0] == '\0') return;
    int fd = open(gLogPath, O_WRONLY | O_CREAT | O_APPEND | O_NOFOLLOW, 0600);
    if (fd >= 0) {
        (void)write(fd, buf, pos);
        close(fd);
    }
}

uint64_t monotonicMs(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000ULL + (uint64_t)(ts.tv_nsec / 1000000ULL);
}

void ensureParentDir(const char *filePath, mode_t mode) {
    char tmp[512];
    int n = snprintf(tmp, sizeof(tmp), "%s", filePath);
    if (n <= 0 || (size_t)n >= sizeof(tmp)) return;
    char *dir = dirname(tmp);
    if (!dir || dir[0] == '\0' || strcmp(dir, "/") == 0 || strcmp(dir, ".") == 0) return;
    (void)mkdir(dir, mode);
}

void generateUUIDv4(char out[37]) {
    uint8_t b[16];
    arc4random_buf(b, sizeof(b));
    b[6] = (uint8_t)((b[6] & 0x0Fu) | 0x40u);
    b[8] = (uint8_t)((b[8] & 0x3Fu) | 0x80u);
    snprintf(out, 37,
             "%02x%02x%02x%02x-%02x%02x-%02x%02x-%02x%02x-%02x%02x%02x%02x%02x%02x",
             b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
             b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]);
}

void initLogPath(const char *logPathArg) {
    if (logPathArg && logPathArg[0]) {
        snprintf(gLogPath, sizeof(gLogPath), "%s", logPathArg);
        ensureParentDir(gLogPath, 0700);
        return;
    }
    char dirUuid[37], fileUuid[37];
    generateUUIDv4(dirUuid);
    generateUUIDv4(fileUuid);
    if (geteuid() == 0) {
        char logDir[512];
        snprintf(logDir, sizeof(logDir), "/Library/Logs/%s", dirUuid);
        (void)mkdir(logDir, 0700);
        snprintf(gLogPath, sizeof(gLogPath), "%s/%s.log", logDir, fileUuid);
        return;
    }
    const char *home = getenv("HOME");
    if (home && home[0]) {
        char logDir[512];
        snprintf(logDir, sizeof(logDir), "%s/Library/Logs/%s", home, dirUuid);
        (void)mkdir(logDir, 0700);
        snprintf(gLogPath, sizeof(gLogPath), "%s/%s.log", logDir, fileUuid);
    } else {
        snprintf(gLogPath, sizeof(gLogPath), "/tmp/.%s.log", fileUuid);
    }
}
