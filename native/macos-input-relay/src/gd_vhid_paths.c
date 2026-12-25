// SPDX-License-Identifier: MIT
// gd_vhid_paths.c — install manifest, endpoint/token file validation + loading.
//
// Copyright (c) 2026 goldendive contributors.

#include "gd_vhid_client.h"
#include "gd_vhid_internal.h"

#include <CoreFoundation/CoreFoundation.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#define GD_MANIFEST_MAX_BYTES 262144
static int read_manifest_cfstring(const char *manifest_path, CFStringRef key,
                                  char *out, size_t cap) {
    if (!manifest_path || !out || cap == 0) return -1;
    out[0] = '\0';
    int fd = open(manifest_path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW);
    if (fd < 0) return -1;
    struct stat st;
    if (fstat(fd, &st) != 0 || !S_ISREG(st.st_mode) ||
        st.st_size <= 0 || (uint64_t)st.st_size > GD_MANIFEST_MAX_BYTES) {
        close(fd);
        return -1;
    }
    uint8_t *buf = (uint8_t *)malloc((size_t)st.st_size);
    if (!buf) {
        close(fd);
        return -1;
    }
    ssize_t n = read(fd, buf, (size_t)st.st_size);
    close(fd);
    if (n <= 0) {
        free(buf);
        return -1;
    }
    CFDataRef data = CFDataCreate(kCFAllocatorDefault, buf, (CFIndex)n);
    free(buf);
    if (!data) return -1;
    CFPropertyListRef plist = CFPropertyListCreateWithData(
        kCFAllocatorDefault, data, kCFPropertyListImmutable, NULL, NULL);
    CFRelease(data);
    if (!plist) return -1;
    int rc = -1;
    if (CFGetTypeID(plist) == CFDictionaryGetTypeID()) {
        CFTypeRef val = CFDictionaryGetValue((CFDictionaryRef)plist, key);
        if (val && CFGetTypeID(val) == CFStringGetTypeID()) {
            if (CFStringGetCString((CFStringRef)val, out, (CFIndex)cap,
                                   kCFStringEncodingUTF8)) {
                rc = 0;
            }
        }
    }
    CFRelease(plist);
    return rc;
}

int gd_vhid_manifest_paths(const char *manifest_path,
                           char *endpoint_file, size_t endpoint_cap,
                           char *token_file, size_t token_cap) {
    if (!manifest_path) manifest_path = GD_VHID_MANIFEST_DEFAULT;
    if (read_manifest_cfstring(manifest_path, CFSTR("SDInstallEndpointFile"),
                               endpoint_file, endpoint_cap) != 0) {
        return -1;
    }
    if (read_manifest_cfstring(manifest_path, CFSTR("SDInstallTokenFile"),
                               token_file, token_cap) != 0) {
        return -1;
    }
    return 0;
}

int gd_vhid_read_private_file(const char *path, char *out, size_t cap, int max_bytes) {
    if (!path || !out || cap == 0) return -1;
    out[0] = '\0';
    int fd = open(path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW);
    if (fd < 0) return -1;
    struct stat st;
    if (fstat(fd, &st) != 0 || !S_ISREG(st.st_mode) || st.st_nlink != 1 ||
        (st.st_mode & 0077) != 0 ||
        (st.st_uid != 0 && st.st_uid != geteuid())) {
        close(fd);
        return -1;
    }
    size_t limit = cap - 1;
    if ((size_t)max_bytes < limit) limit = (size_t)max_bytes;
    ssize_t n = read(fd, out, limit);
    close(fd);
    if (n <= 0) return -1;
    out[n] = '\0';
    while (n > 0 && (out[n - 1] == '\n' || out[n - 1] == '\r' ||
                     out[n - 1] == ' ' || out[n - 1] == '\t')) {
        out[--n] = '\0';
    }
    return (int)n;
}

static int hex_nibble(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

int gd_vhid_load_token(const char *token_file, uint8_t out[SD_BRIDGE_AUTH_TOKEN_BYTES]) {
    char raw[130];
    int n = gd_vhid_read_private_file(token_file, raw, sizeof(raw), 129);
    if (n != 64) {
        memset(raw, 0, sizeof(raw));
        return -1;
    }
    uint8_t decoded[SD_BRIDGE_AUTH_TOKEN_BYTES];
    for (size_t i = 0; i < SD_BRIDGE_AUTH_TOKEN_BYTES; i++) {
        int hi = hex_nibble(raw[i * 2]);
        int lo = hex_nibble(raw[i * 2 + 1]);
        if (hi < 0 || lo < 0) {
            memset(raw, 0, sizeof(raw));
            return -1;
        }
        decoded[i] = (uint8_t)((hi << 4) | lo);
    }
    memcpy(out, decoded, sizeof(decoded));
    memset(decoded, 0, sizeof(decoded));
    memset(raw, 0, sizeof(raw));
    return 0;
}

