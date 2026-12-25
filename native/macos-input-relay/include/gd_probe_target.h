// SPDX-License-Identifier: MIT
// gd_probe_target.h — disposable probe target window (privacy-safe logging).

#ifndef GD_PROBE_TARGET_H
#define GD_PROBE_TARGET_H

int gd_probe_target_run(int seconds, const char *log_path, int activate);
int gd_probe_frontmost_pid(void);

#endif // GD_PROBE_TARGET_H
