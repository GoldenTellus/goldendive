// SPDX-License-Identifier: MIT
// gd_dev_learn.c — VHID registry IDs + hardware device-ID learning (pure).

#include "gd_dev_learn.h"

#include <string.h>

void gd_dev_learn_init(gd_dev_learn *d) {
    if (!d) return;
    memset(d, 0, sizeof(*d));
}

void gd_dev_learn_set_vhid(gd_dev_learn *d, int64_t kbd_id, int64_t mouse_id) {
    if (!d) return;
    if (kbd_id != 0) {
        d->vhid_kbd_id = kbd_id;
        d->vhid_kbd_known = 1;
    }
    if (mouse_id != 0) {
        d->vhid_mouse_id = mouse_id;
        d->vhid_mouse_known = 1;
    }
}

int gd_dev_learn_is_vhid_kbd(const gd_dev_learn *d, int64_t f87) {
    return d && d->vhid_kbd_known && f87 != 0 && f87 == d->vhid_kbd_id;
}

int gd_dev_learn_is_vhid_mouse(const gd_dev_learn *d, int64_t f87) {
    return d && d->vhid_mouse_known && f87 != 0 && f87 == d->vhid_mouse_id;
}

int gd_dev_learn_kbd_known(const gd_dev_learn *d) {
    return d ? d->learned_kbd_known : 0;
}

int gd_dev_learn_mouse_known(const gd_dev_learn *d) {
    return d ? d->learned_mouse_known : 0;
}

int64_t gd_dev_learn_kbd_id(const gd_dev_learn *d) {
    return d ? d->learned_kbd_id : 0;
}

int64_t gd_dev_learn_mouse_id(const gd_dev_learn *d) {
    return d ? d->learned_mouse_id : 0;
}

static void candidate_note(gd_dev_candidate *c, int64_t f87) {
    if (c->count > 0 && c->candidates[c->count - 1] == f87) {
        if (c->seen < 1000000) c->seen++;
        return;
    }
    if (c->count >= GD_DEV_CAND_MAX) {
        memmove(&c->candidates[0], &c->candidates[1],
                sizeof(c->candidates[0]) * (GD_DEV_CAND_MAX - 1));
        c->count = GD_DEV_CAND_MAX - 1;
    }
    c->candidates[c->count++] = f87;
    c->seen = 1;
}

static int candidate_stable(const gd_dev_candidate *c, int64_t f87) {
    return c->count > 0 && c->candidates[c->count - 1] == f87 && c->seen >= 2;
}

int gd_dev_learn_observe(gd_dev_learn *d, int is_keyboard_event, int64_t f87) {
    if (!d || f87 == 0) return 0;
    if (gd_dev_learn_is_vhid_kbd(d, f87) || gd_dev_learn_is_vhid_mouse(d, f87)) {
        return 0;
    }
    if (is_keyboard_event) {
        d->observed_kbd++;
        int64_t *slot = &d->learned_kbd_id;
        int *known = &d->learned_kbd_known;
        if (!*known) {
            *slot = f87;
            *known = 1;
            return 1;
        }
        if (*slot == f87) return 0;
        candidate_note(&d->kbd_cand, f87);
        if (candidate_stable(&d->kbd_cand, f87)) {
            *slot = f87;
            d->kbd_cand.count = 0;
            d->kbd_cand.seen = 0;
            return 1;
        }
        return 0;
    }
    d->observed_mouse++;
    int64_t *slot = &d->learned_mouse_id;
    int *known = &d->learned_mouse_known;
    if (!*known) {
        *slot = f87;
        *known = 1;
        return 1;
    }
    if (*slot == f87) return 0;
    candidate_note(&d->mouse_cand, f87);
    if (candidate_stable(&d->mouse_cand, f87)) {
        *slot = f87;
        d->mouse_cand.count = 0;
        d->mouse_cand.seen = 0;
        return 1;
    }
    return 0;
}
