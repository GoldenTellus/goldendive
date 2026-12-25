// SPDX-License-Identifier: MIT
// gd_ime_cache.h — PID + start-time keyed input-method classification cache.
//
// Ported from Skypro v0.0.6 (155208f) src/app/sd_event_tap.m SDImeCacheEntry.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#ifndef GD_IME_CACHE_H
#define GD_IME_CACHE_H

#include <stdint.h>
#include <sys/types.h>

#define GD_IME_CACHE_CAP 16

typedef struct {
    pid_t pid;
    uint64_t start_sec;
    uint64_t start_usec;
    int is_ime;
} gd_ime_cache_entry;

typedef struct {
    gd_ime_cache_entry entries[GD_IME_CACHE_CAP];
    int next;
    uint64_t hits;
    uint64_t misses;
} gd_ime_cache;

void gd_ime_cache_init(gd_ime_cache *c);

// Lookup keyed by (pid, start_sec, start_usec). Returns 1 on hit (value 0/1
// written to *out_is_ime), 0 on miss. PID reuse changes start time => miss.
int gd_ime_cache_get(const gd_ime_cache *c, pid_t pid, uint64_t start_sec,
                     uint64_t start_usec, int *out_is_ime);

// Insert/replace ring entry. Returns 1 if an existing (pid,start) was updated.
int gd_ime_cache_put(gd_ime_cache *c, pid_t pid, uint64_t start_sec,
                     uint64_t start_usec, int is_ime);

#endif // GD_IME_CACHE_H
