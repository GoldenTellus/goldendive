// SPDX-License-Identifier: MIT
// gd_sender_identity.c — PID + start time + SecCode signing identity lookup.
//
// Copyright (c) 2026 goldendive contributors.

#include "gd_sender_identity.h"

#include <CoreFoundation/CoreFoundation.h>
#include <Security/SecBase.h>
#include <Security/SecCode.h>
#include <unistd.h>
#include <libproc.h>
#include <string.h>

#ifndef CS_ADHOC
#define CS_ADHOC 0x00000002u
#endif
#ifndef CS_PLATFORM_BINARY
#define CS_PLATFORM_BINARY 0x04000000u
#endif

static void copy_cfstring(CFStringRef s, char *dst, size_t cap) {
    if (!dst || cap == 0) return;
    dst[0] = '\0';
    if (!s || CFGetTypeID(s) != CFStringGetTypeID()) return;
    if (!CFStringGetCString(s, dst, (CFIndex)cap, kCFStringEncodingUTF8)) {
        dst[0] = '\0';
    }
}

static void read_sec_signature(pid_t pid, gd_sender_identity *out) {
    CFNumberRef pidNum = CFNumberCreate(kCFAllocatorDefault, kCFNumberIntType, &pid);
    if (!pidNum) return;
    const void *keys[] = { kSecGuestAttributePid };
    const void *vals[] = { pidNum };
    CFDictionaryRef attrs = CFDictionaryCreate(kCFAllocatorDefault, keys, vals, 1,
                                               &kCFTypeDictionaryKeyCallBacks,
                                               &kCFTypeDictionaryValueCallBacks);
    CFRelease(pidNum);
    if (!attrs) return;

    SecCodeRef code = NULL;
    OSStatus st = SecCodeCopyGuestWithAttributes(NULL, attrs, kSecCSDefaultFlags, &code);
    CFRelease(attrs);
    if (st != errSecSuccess || !code) return;

    CFDictionaryRef info = NULL;
    st = SecCodeCopySigningInformation(code, kSecCSSigningInformation, &info);
    CFRelease(code);
    if (st != errSecSuccess || !info) return;

    CFStringRef ident = (CFStringRef)CFDictionaryGetValue(info, kSecCodeInfoIdentifier);
    CFStringRef team = (CFStringRef)CFDictionaryGetValue(info, kSecCodeInfoTeamIdentifier);
    copy_cfstring(ident, out->identifier, sizeof(out->identifier));
    copy_cfstring(team, out->team_id, sizeof(out->team_id));

    CFNumberRef flagsNum = (CFNumberRef)CFDictionaryGetValue(info, kSecCodeInfoFlags);
    uint32_t flags = 0;
    if (flagsNum && CFGetTypeID(flagsNum) == CFNumberGetTypeID()) {
        int32_t v = 0;
        if (CFNumberGetValue(flagsNum, kCFNumberSInt32Type, &v)) flags = (uint32_t)v;
    }
    uint32_t idFlags = 0;
    if (out->identifier[0] != '\0') idFlags |= GD_IDENTITY_FLAG_VALID_SIGNATURE;
    if (flags & CS_ADHOC) idFlags |= GD_IDENTITY_FLAG_ADHOC;
    if (flags & CS_PLATFORM_BINARY) idFlags |= GD_IDENTITY_FLAG_PLATFORM_BINARY;
    out->identity_flags = idFlags;
    CFRelease(info);
}

int gd_sender_identity_query(pid_t pid, gd_sender_identity *out) {
    if (!out || pid <= 0) return -1;
    memset(out, 0, sizeof(*out));
    out->pid = pid;

    struct proc_bsdinfo bi;
    int n = proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &bi, (int)sizeof(bi));
    if (n != (int)sizeof(bi)) return -1;
    out->start_sec = (uint64_t)bi.pbi_start_tvsec;
    out->start_usec = (uint64_t)bi.pbi_start_tvusec;
    read_sec_signature(pid, out);
    return 0;
}

int gd_sender_identity_self(gd_sender_identity *out) {
    return gd_sender_identity_query(getpid(), out);
}
