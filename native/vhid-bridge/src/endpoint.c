// SPDX-License-Identifier: MIT
// endpoint.c — allowed-uid resolution, socket ownership, and endpoint publishing.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/bridge/SkyProHIDBridge.c.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "bridge.h"

#include <errno.h>
#include <fcntl.h>
#include <pwd.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

uid_t gAllowedUid = 0;
gid_t gAllowedGid = (gid_t)-1; // (gid_t)-1 = keep existing gid (getpwuid miss / non-root)

static int gAllowedUidExplicit = 0;

static uid_t resolveDefaultAllowedUid(void) {
    if (geteuid() != 0) {
        return geteuid();
    }
    struct stat st;
    if (stat("/dev/console", &st) == 0) {
        return st.st_uid;
    }
    return 0;
}

void initAllowedIdentity(int hasExplicitUid, uid_t allowedUid) {
    if (hasExplicitUid) {
        gAllowedUid = allowedUid;
        gAllowedUidExplicit = 1;
    }
    if (!gAllowedUidExplicit) {
        gAllowedUid = resolveDefaultAllowedUid();
    }
    gAllowedGid = (gid_t)-1;
    if (geteuid() == 0 && gAllowedUid != 0) {
        struct passwd *pw = getpwuid(gAllowedUid);
        if (pw != NULL) {
            gAllowedGid = pw->pw_gid;
        }
    }
}

// Apply 0600 mode BEFORE transferring ownership to non-root gAllowedUid, using symlink-safe
// lchmod/lchown so root never modifies mode on a path after handing ownership to a non-root user.
int applySocketOwnerAndMode(const char *path) {
    if (lchmod(path, 0600) != 0) {
        int err = errno;
        blog("bridge lchmod(%s, 0600) failed: %s", path, strerror(err));
        errno = err;
        return -1;
    }
    if (geteuid() == 0 && gAllowedUid != 0) {
        if (lchown(path, gAllowedUid, gAllowedGid) != 0) {
            int err = errno;
            blog("bridge lchown(%s -> uid %u) failed: %s",
                 path, (unsigned)gAllowedUid, strerror(err));
            errno = err;
            return -1;
        }
    }
    return 0;
}

int publishEndpointFile(const char *endpointFile, const char *sockPath) {
    if (!endpointFile || !endpointFile[0]) return 0;
    ensureParentDir(endpointFile, 0755);
    uint8_t rnd[6];
    arc4random_buf(rnd, sizeof(rnd));
    char tmpPath[560];
    int tlen = snprintf(tmpPath, sizeof(tmpPath), "%s.tmp.%d.%02x%02x%02x%02x%02x%02x",
                        endpointFile, (int)getpid(),
                        rnd[0], rnd[1], rnd[2], rnd[3], rnd[4], rnd[5]);
    if (tlen < 0 || (size_t)tlen >= sizeof(tmpPath)) {
        errno = ENAMETOOLONG;
        return -1;
    }
    // Create the temporary endpoint file owner-only, write content before transferring ownership.
    int fd = open(tmpPath, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW, 0600);
    if (fd < 0) return -1;
    if (fchmod(fd, 0600) != 0) {
        int err = errno;
        close(fd);
        unlink(tmpPath);
        errno = err;
        return -1;
    }
    char line[128];
    int len = snprintf(line, sizeof(line), "%s\n", sockPath);
    int wrc = (len > 0 && (size_t)len < sizeof(line) && writeAll(fd, line, (size_t)len) == 0) ? 0 : -1;
    if (wrc == 0 && geteuid() == 0 && gAllowedUid != 0) {
        if (fchown(fd, gAllowedUid, gAllowedGid) != 0) {
            int err = errno;
            close(fd);
            unlink(tmpPath);
            errno = err;
            return -1;
        }
    }
    if (close(fd) != 0) wrc = -1;
    if (wrc != 0) {
        unlink(tmpPath);
        return -1;
    }
    if (rename(tmpPath, endpointFile) != 0) {
        int err = errno;
        unlink(tmpPath);
        errno = err;
        return -1;
    }
    return 0;
}
