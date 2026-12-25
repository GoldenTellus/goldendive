// SPDX-License-Identifier: MIT
// gd_event_extract.h — CGEvent <-> gd_active_event conversion (privacy-safe).
//
// Only integer fields, keycodes, coordinates and scroll deltas are read or
// written. Unicode strings, characters, clipboard and password content are
// never accessed.
// Copyright (c) 2026 goldendive contributors.

#ifndef GD_EVENT_EXTRACT_H
#define GD_EVENT_EXTRACT_H

#include "gd_active.h"

#include <CoreGraphics/CoreGraphics.h>

void gd_event_from_cg(int32_t tap_id, uint64_t generation, CGEventType type,
                      CGEventRef ev, uint64_t now_usec, gd_active_event *out);
void gd_event_apply_to_cg(const gd_active_result *res, CGEventRef ev);

#endif // GD_EVENT_EXTRACT_H
