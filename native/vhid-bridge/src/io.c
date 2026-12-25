// SPDX-License-Identifier: MIT
// io.c — big-endian codecs and full-buffer socket I/O helpers.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/bridge/SkyProHIDBridge.c.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "bridge.h"

#include <errno.h>
#include <poll.h>
#include <unistd.h>

void encodeBE32(uint8_t out[4], uint32_t v) {
    out[0] = (uint8_t)((v >> 24) & 0xFF);
    out[1] = (uint8_t)((v >> 16) & 0xFF);
    out[2] = (uint8_t)((v >> 8)  & 0xFF);
    out[3] = (uint8_t)(v & 0xFF);
}

uint32_t decodeBE32(const uint8_t in[4]) {
    return ((uint32_t)in[0] << 24) |
           ((uint32_t)in[1] << 16) |
           ((uint32_t)in[2] << 8)  |
           (uint32_t)in[3];
}

void encodeBE64(uint8_t out[8], uint64_t v) {
    out[0] = (uint8_t)((v >> 56) & 0xFF);
    out[1] = (uint8_t)((v >> 48) & 0xFF);
    out[2] = (uint8_t)((v >> 40) & 0xFF);
    out[3] = (uint8_t)((v >> 32) & 0xFF);
    out[4] = (uint8_t)((v >> 24) & 0xFF);
    out[5] = (uint8_t)((v >> 16) & 0xFF);
    out[6] = (uint8_t)((v >> 8)  & 0xFF);
    out[7] = (uint8_t)(v & 0xFF);
}

uint64_t decodeBE64(const uint8_t in[8]) {
    return ((uint64_t)in[0] << 56) |
           ((uint64_t)in[1] << 48) |
           ((uint64_t)in[2] << 40) |
           ((uint64_t)in[3] << 32) |
           ((uint64_t)in[4] << 24) |
           ((uint64_t)in[5] << 16) |
           ((uint64_t)in[6] << 8)  |
           (uint64_t)in[7];
}

int writeAll(int fd, const void *buf, size_t len) {
    const uint8_t *p = (const uint8_t *)buf;
    size_t sent = 0;
    while (sent < len) {
        ssize_t n = write(fd, p + sent, len - sent);
        if (n < 0) {
            if (errno == EINTR) continue;
            if (errno == EAGAIN || errno == EWOULDBLOCK) {
                struct pollfd pfd = { fd, POLLOUT, 0 };
                int pr = poll(&pfd, 1, 50);
                if (pr > 0 && (pfd.revents & POLLOUT)) continue;
            }
            return -1;
        }
        if (n == 0) return -1;
        sent += (size_t)n;
    }
    return 0;
}

int readExact(int fd, void *buf, size_t len) {
    uint8_t *p = (uint8_t *)buf;
    size_t got = 0;
    while (got < len) {
        ssize_t n = read(fd, p + got, len - got);
        if (n < 0) {
            if (errno == EINTR) continue;
            return -1;
        }
        if (n == 0) return 0; // EOF
        got += (size_t)n;
    }
    return 1;
}
