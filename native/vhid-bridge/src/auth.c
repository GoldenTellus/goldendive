// SPDX-License-Identifier: MIT
// auth.c — request-level bridge token loading, constant-time verification and audit.
//
// Modifications Copyright (c) 2026 goldendive contributors.
// Ported/adapted from Skypro v0.0.6 (155208f) authless getpeereid bridge; request
// token/audit is a goldendive boundary requirement (scope C-08, AGENTS §2.3).

#include "bridge.h"

#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

uint8_t gAuthToken[SD_BRIDGE_AUTH_TOKEN_BYTES];
int gAuthTokenSet = 0;

static int hexVal(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

// Load a 64-hex-character token (one optional trailing newline) from a regular,
// non-symlink file mode 0600 owned by root or gAllowedUid. Never logs the token.
int initAuthToken(const char *path) {
    if (!path || !path[0]) {
        fprintf(stderr, "ERROR: --auth-token-file is required\n");
        errno = EINVAL;
        return -1;
    }
    int fd = open(path, O_RDONLY | O_NOFOLLOW | O_CLOEXEC);
    if (fd < 0) {
        fprintf(stderr, "ERROR: cannot open auth token file %s: %s\n", path, strerror(errno));
        return -1;
    }
    struct stat st;
    if (fstat(fd, &st) != 0) {
        int err = errno;
        close(fd);
        fprintf(stderr, "ERROR: cannot stat auth token file %s: %s\n", path, strerror(err));
        errno = err;
        return -1;
    }
    if (!S_ISREG(st.st_mode) || st.st_nlink != 1 || (st.st_mode & 0077) != 0 ||
        (st.st_uid != 0 && st.st_uid != gAllowedUid)) {
        close(fd);
        fprintf(stderr, "ERROR: auth token file %s must be a regular 0600 non-symlink file owned by root or allowed uid\n", path);
        errno = EPERM;
        return -1;
    }
    char raw[130];
    ssize_t n = read(fd, raw, sizeof(raw) - 1);
    int readErr = errno;
    close(fd);
    if (n < 0) {
        fprintf(stderr, "ERROR: cannot read auth token file %s: %s\n", path, strerror(readErr));
        errno = readErr;
        return -1;
    }
    if (n == 0 || (size_t)n >= sizeof(raw) - 1) {
        fprintf(stderr, "ERROR: auth token file %s has invalid length\n", path);
        errno = EINVAL;
        return -1;
    }
    size_t len = (size_t)n;
    while (len > 0 && (raw[len - 1] == '\n' || raw[len - 1] == '\r')) len--;
    if (len != SD_BRIDGE_AUTH_TOKEN_BYTES * 2) {
        fprintf(stderr, "ERROR: auth token file %s must contain 64 hex characters\n", path);
        errno = EINVAL;
        return -1;
    }
    uint8_t decoded[SD_BRIDGE_AUTH_TOKEN_BYTES];
    for (size_t i = 0; i < SD_BRIDGE_AUTH_TOKEN_BYTES; i++) {
        int hi = hexVal(raw[i * 2]);
        int lo = hexVal(raw[i * 2 + 1]);
        if (hi < 0 || lo < 0) {
            fprintf(stderr, "ERROR: auth token file %s contains non-hex characters\n", path);
            errno = EINVAL;
            return -1;
        }
        decoded[i] = (uint8_t)((hi << 4) | lo);
    }
    memcpy(gAuthToken, decoded, sizeof(decoded));
    memset(decoded, 0, sizeof(decoded));
    memset(raw, 0, sizeof(raw));
    gAuthTokenSet = 1;
    return 0;
}

int bridgeVerifyAuthToken(const void *candidate, size_t candidateLen) {
    if (!gAuthTokenSet || candidateLen != SD_BRIDGE_AUTH_TOKEN_BYTES) return 0;
    const uint8_t *p = (const uint8_t *)candidate;
    volatile uint8_t diff = 0;
    for (size_t i = 0; i < SD_BRIDGE_AUTH_TOKEN_BYTES; i++) {
        diff |= (uint8_t)(p[i] ^ gAuthToken[i]);
    }
    return diff == 0;
}

// Return 1 only when all non-token payload bytes are zero (strict framing).
int bridgeAuthPayloadTailEmpty(const uint8_t raw[68]) {
    uint8_t any = 0;
    for (size_t i = SD_BRIDGE_AUTH_TOKEN_BYTES; i < 68; i++) any |= raw[i];
    return any == 0;
}
