// SPDX-License-Identifier: MIT
// endpoint_path.c — strict endpoint socket path validation and stale cleanup.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/bridge/SkyProHIDBridge.c.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "bridge.h"

#include <ctype.h>
#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

// Strict endpoint content validation. The endpoint file is owned/writable by the
// allowed non-root uid, so its content is untrusted. Accept only the exact
// bridge-generated hidden socket format "/tmp/.<uuidv4>.sock" (47 chars):
// lowercase hex UUIDv4 with version nibble 4, variant nibble 8/9/a/b, and
// hyphens at the 8-4-4-4-12 positions. No other slashes, "..", whitespace, or
// characters can pass, so a tampered endpoint file cannot name an arbitrary
// system path for unlink().
int isValidEndpointSocketPath(const char *s) {
    if (!s || strlen(s) != 47) return 0;
    if (memcmp(s, "/tmp/.", 6) != 0) return 0;
    if (memcmp(s + 42, ".sock", 5) != 0) return 0;
    for (int i = 0; i < 36; i++) {
        char c = s[6 + i];
        if (i == 8 || i == 13 || i == 18 || i == 23) {
            if (c != '-') return 0;
        } else if (i == 14) {
            if (c != '4') return 0;
        } else if (i == 19) {
            if (c != '8' && c != '9' && c != 'a' && c != 'b') return 0;
        } else if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'))) {
            return 0;
        }
    }
    return 1;
}

void cleanupStaleEndpointSocket(const char *endpointFile) {
    if (!endpointFile || !endpointFile[0]) return;
    int fd = open(endpointFile, O_RDONLY | O_NOFOLLOW | O_NONBLOCK);
    if (fd < 0) return;
    struct stat fst;
    if (fstat(fd, &fst) != 0 || !S_ISREG(fst.st_mode)) {
        close(fd);
        return;
    }
    char raw[256];
    size_t total = 0;
    int tooLong = 0;
    for (;;) {
        ssize_t n = read(fd, raw + total, sizeof(raw) - 1 - total);
        if (n < 0) {
            if (errno == EINTR) continue;
            close(fd);
            return;
        }
        if (n == 0) break;
        total += (size_t)n;
        if (total == sizeof(raw) - 1) {
            tooLong = 1;
            break;
        }
    }
    close(fd);
    if (total == 0 || tooLong) return;
    raw[total] = '\0';

    // Strip ASCII whitespace on both ends, then require the exact strict format.
    size_t start = 0;
    while (start < total && isspace((unsigned char)raw[start])) start++;
    size_t end = total;
    while (end > start && isspace((unsigned char)raw[end - 1])) end--;
    size_t len = end - start;
    if (len != 47) return;
    char oldPath[48];
    memcpy(oldPath, raw + start, len);
    oldPath[len] = '\0';
    if (!isValidEndpointSocketPath(oldPath)) return;

    // Only unlink an existing Unix socket owned by root or gAllowedUid; never follow symlinks.
    struct stat st;
    if (lstat(oldPath, &st) != 0) return;
    if (!S_ISSOCK(st.st_mode)) return;
    if (geteuid() == 0 && st.st_uid != 0 && st.st_uid != gAllowedUid) return;
    (void)unlink(oldPath);
}
