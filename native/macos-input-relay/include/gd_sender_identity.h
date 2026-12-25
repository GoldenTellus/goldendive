// SPDX-License-Identifier: MIT
// gd_sender_identity.h — Runtime sender identity (PID + start time + SecCode
// signing identifier / Team ID) for the C-08 whitelist.
//
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_SENDER_IDENTITY_H
#define GD_SENDER_IDENTITY_H

#include "gd_input_filter.h"

#include <sys/types.h>

// Query a running process. Returns 0 on success (identity may still have an
// empty identifier if unsigned/unreadable; whitelist matching will reject it),
// -1 if the process/start time cannot be read.
int gd_sender_identity_query(pid_t pid, gd_sender_identity *out);

// Query the current process (used by the probe/tests to build its own entry).
int gd_sender_identity_self(gd_sender_identity *out);

#endif // GD_SENDER_IDENTITY_H
