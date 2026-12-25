// SPDX-License-Identifier: MIT
// gd_skylight.h — Optional private SkyLight/SLPS injection via dlsym.
//
// Technique follows OpenSkydive native/Sources/OSDNative/Pointer/SkyLight.swift
// (which credits trycua/cua, MIT). Goldendive keeps graceful symbol failure so
// the probe reports availability instead of assuming private APIs exist.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_SKYLIGHT_H
#define GD_SKYLIGHT_H

#include <CoreGraphics/CoreGraphics.h>
#include <stdint.h>
#include <sys/types.h>

typedef struct {
    int post_to_pid;
    int set_auth;
    int post_record;
    int window_owner;
    int connection_psn;
    int main_connection;
    int auth_class;
} gd_skylight_symbols;

// Load SkyLight once and report which symbols resolved.
int gd_skylight_init(gd_skylight_symbols *out_symbols);
int gd_skylight_available(void);

// Returns 0 on success, -1 if SLEventPostToPid is missing, -2 on auth failure.
// `keyboard` attempts SLSEventAuthenticationMessage attachment (macOS 15+).
int gd_skylight_post_event(CGEventRef ev, pid_t pid, int keyboard,
                           int *out_auth_attached);
int gd_skylight_set_window_location(CGEventRef ev, CGPoint pt);

// SLPSPostEventRecordTo: deliver AppKit activation/make-key records to a pid
// without changing the front app. Returns 0 on success, negative on failure.
int gd_skylight_post_activation(pid_t pid, uint32_t window_id, int active);
int gd_skylight_make_key(pid_t pid, uint32_t window_id);

// JSON-safe availability summary, e.g. "available" or "missing:SLEventPostToPid".
const char *gd_skylight_status_text(void);

#endif // GD_SKYLIGHT_H
