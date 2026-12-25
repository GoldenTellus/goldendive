// SPDX-License-Identifier: MIT
// gd_same_window.h — Pure same-window confirmation policy for PostToPid mouse.
//
// C-03/C-08: a directed mouse/scroll PostToPid event may only use HID when the
// target PID equals the foreground PID and the event is confirmed to target
// the foreground key window. Runtime obtains (foreground_pid,
// frontmost_window_id) from CGWindowList; this policy is fail-closed: missing
// or contradicting window evidence never confirms.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_SAME_WINDOW_H
#define GD_SAME_WINDOW_H

#include <stdint.h>

// `f51` is the event window number, `f91`/`f92` are the window-under-pointer
// fields. At least one must equal `frontmost_window_id`; any non-zero field
// that names a different window contradicts the confirmation.
int gd_same_window_confirm(int target_pid, int64_t f51, int64_t f91, int64_t f92,
                           int foreground_pid, int frontmost_window_id);

#endif // GD_SAME_WINDOW_H
