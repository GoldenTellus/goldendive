// SPDX-License-Identifier: MIT
// gd_same_window.c — Pure same-window policy (no window server calls).

#include "gd_same_window.h"

int gd_same_window_confirm(int target_pid, int64_t f51, int64_t f91, int64_t f92,
                           int foreground_pid, int frontmost_window_id) {
    if (target_pid <= 0 || foreground_pid <= 0) return 0;
    if (target_pid != foreground_pid) return 0;
    if (frontmost_window_id <= 0) return 0;

    int64_t fg = (int64_t)frontmost_window_id;
    int matched = 0;
    const int64_t windows[3] = { f51, f91, f92 };
    for (int i = 0; i < 3; i++) {
        if (windows[i] == 0) continue;
        if (windows[i] == fg) {
            matched = 1;
        } else {
            // Explicitly points at another window; fail closed even if another
            // field happens to match.
            return 0;
        }
    }
    return matched;
}
