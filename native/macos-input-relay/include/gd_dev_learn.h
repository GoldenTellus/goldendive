// SPDX-License-Identifier: MIT
// gd_dev_learn.h — VHID registry IDs and hardware device-ID learning.
//
// Registry IDs (f87) identify whether an event came from the virtual HID
// device. VHID IDs come from IOKit (IOHIDEventService registry entries); real
// physical device IDs are learned from physical events so passthrough
// normalization and physical-takeover detection know which devices are not
// ours. Learning is bounded (candidate history) and never trusts f87==0.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_DEV_LEARN_H
#define GD_DEV_LEARN_H

#include <stdint.h>

#define GD_DEV_CAND_MAX 4

typedef struct {
    int64_t candidates[GD_DEV_CAND_MAX];
    int count;
    int64_t seen;
} gd_dev_candidate;

typedef struct {
    int64_t vhid_kbd_id;
    int64_t vhid_mouse_id;
    int vhid_kbd_known;
    int vhid_mouse_known;

    int64_t learned_kbd_id;
    int64_t learned_mouse_id;
    int learned_kbd_known;
    int learned_mouse_known;

    gd_dev_candidate kbd_cand;
    gd_dev_candidate mouse_cand;

    uint64_t observed_kbd;
    uint64_t observed_mouse;
} gd_dev_learn;

void gd_dev_learn_init(gd_dev_learn *d);
void gd_dev_learn_set_vhid(gd_dev_learn *d, int64_t kbd_id, int64_t mouse_id);
int gd_dev_learn_is_vhid_kbd(const gd_dev_learn *d, int64_t f87);
int gd_dev_learn_is_vhid_mouse(const gd_dev_learn *d, int64_t f87);
int gd_dev_learn_kbd_known(const gd_dev_learn *d);
int gd_dev_learn_mouse_known(const gd_dev_learn *d);
int64_t gd_dev_learn_kbd_id(const gd_dev_learn *d);
int64_t gd_dev_learn_mouse_id(const gd_dev_learn *d);

// Observe a physical (non-synthetic, non-VHID) event. An id is learned
// immediately when none is known; replacing a different learned id requires
// two consecutive observations of the new id.
int gd_dev_learn_observe(gd_dev_learn *d, int is_keyboard_event, int64_t f87);

#endif // GD_DEV_LEARN_H
