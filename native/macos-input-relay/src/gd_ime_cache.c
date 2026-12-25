// SPDX-License-Identifier: MIT
// gd_ime_cache.c — PID/start input-method cache.
//
// Ported from Skypro v0.0.6 (155208f) src/app/sd_event_tap.m.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "gd_ime_cache.h"

#include <string.h>

void gd_ime_cache_init(gd_ime_cache *c) {
    if (!c) return;
    memset(c, 0, sizeof(*c));
    for (int i = 0; i < GD_IME_CACHE_CAP; i++) {
        c->entries[i].pid = -1;
    }
}

int gd_ime_cache_get(const gd_ime_cache *c, pid_t pid, uint64_t start_sec,
                     uint64_t start_usec, int *out_is_ime) {
    if (!c || pid <= 0) return 0;
    for (int i = 0; i < GD_IME_CACHE_CAP; i++) {
        const gd_ime_cache_entry *e = &c->entries[i];
        if (e->pid == pid && e->start_sec == start_sec &&
            e->start_usec == start_usec) {
            if (out_is_ime) *out_is_ime = e->is_ime;
            return 1;
        }
    }
    return 0;
}

int gd_ime_cache_put(gd_ime_cache *c, pid_t pid, uint64_t start_sec,
                     uint64_t start_usec, int is_ime) {
    if (!c || pid <= 0) return 0;
    for (int i = 0; i < GD_IME_CACHE_CAP; i++) {
        gd_ime_cache_entry *e = &c->entries[i];
        if (e->pid == pid && e->start_sec == start_sec &&
            e->start_usec == start_usec) {
            e->is_ime = is_ime ? 1 : 0;
            return 1;
        }
    }
    gd_ime_cache_entry *slot = &c->entries[c->next % GD_IME_CACHE_CAP];
    slot->pid = pid;
    slot->start_sec = start_sec;
    slot->start_usec = start_usec;
    slot->is_ime = is_ime ? 1 : 0;
    c->next = (c->next + 1) % GD_IME_CACHE_CAP;
    return 0;
}
