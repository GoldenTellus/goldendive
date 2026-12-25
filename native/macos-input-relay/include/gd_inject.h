// SPDX-License-Identifier: MIT
// gd_inject.h — Injection paths for the T1–T8 visibility probe.
// Only keycodes/use codes/coordinates/field numbers are ever logged.

#ifndef GD_INJECT_H
#define GD_INJECT_H

#include "goldendive_vhid_proto.h"

#include <CoreGraphics/CoreGraphics.h>
#include <stdint.h>
#include <sys/types.h>

typedef enum {
    GD_INJ_HID = 0,
    GD_INJ_SESSION = 1,
    GD_INJ_ANNOTATED = 2,
    GD_INJ_POSTPID = 3,
    GD_INJ_VHID_KEY = 4,
    GD_INJ_VHID_POINT = 5,
    GD_INJ_SKYLIGHT_KEY = 6,
    GD_INJ_SKYLIGHT_MOUSE = 7,
    GD_INJ_SKYLIGHT_SCROLL = 8,
    GD_INJ_SLPS = 9,
    GD_INJ_SYSTEM_DEFINED = 10,
    GD_INJ_IME_NOTE = 11,
} gd_inject_path;

enum {
    GD_SRC_NULL = 0,
    GD_SRC_HID = 1,
    GD_SRC_COMBINED = 2,
    GD_SRC_PRIVATE = 3,
};

enum {
    GD_POST_HID = 0,
    GD_POST_SESSION = 1,
    GD_POST_ANNOTATED = 2,
    GD_POST_PID = 3,
};

typedef struct {
    gd_inject_path path;
    pid_t target_pid;
    int32_t event_type;       // 0 => derive key tap or mouse click
    uint16_t keycode;
    CGEventFlags cg_flags;
    int mouse_button;         // 0 left, 1 right, 2 other
    double x;
    double y;
    int has_point;
    int scroll_dy;
    int scroll_dx;
    int scroll_pixel;
    int click_count;
    int hold_ms;
    int key_down_only;
    int key_up_only;

    int source_kind;          // GD_SRC_*
    int apply_fields;
    int64_t set_f40, set_f41, set_f42, set_f45, set_f51, set_f87, set_f91, set_f92;
    int64_t set_f101;
    int apply_f101;

    int post_location;        // GD_POST_* for GD_INJ_SYSTEM_DEFINED
    uint32_t window_id;       // SLPS makeKey
    int slps_active;          // 1 activation, 0 makeKey

    uint8_t vhid_modifiers;
    uint32_t vhid_buttons;
    int vhid_dx, vhid_dy, vhid_wheel_y, vhid_wheel_x;

    const char *manifest_path;
    const char *override_endpoint_file;
    const char *override_token_file;
    int allow_same_uid_bridge;
} gd_inject_spec;

typedef struct {
    int ok;
    int available;
    int auth_attached;
    char status[32];   // "ok" | "unavailable" | "error" | "skipped"
    char detail[160];
    int has_bridge_reply;
    SDBridgeReply bridge_reply;
} gd_inject_result;

void gd_inject_spec_init(gd_inject_spec *s);
void gd_inject_result_init(gd_inject_result *r);
const char *gd_inject_path_name(gd_inject_path p);
int gd_inject_once(const gd_inject_spec *s, gd_inject_result *out);

#endif // GD_INJECT_H
