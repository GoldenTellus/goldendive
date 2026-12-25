// SPDX-License-Identifier: MIT
// gd_worker_entry.h — In-process relay worker CLI entry for app embedding.

#ifndef GD_WORKER_ENTRY_H
#define GD_WORKER_ENTRY_H

#ifdef __cplusplus
extern "C" {
#endif

// Runs the relay worker CLI in the current process.
// argv[0] is the program name; argv[1..argc-1] are worker CLI options.
// Returns the worker exit code without calling exit().
int gd_worker_entry_main(int argc, char **argv);

#ifdef __cplusplus
}
#endif

#endif // GD_WORKER_ENTRY_H
