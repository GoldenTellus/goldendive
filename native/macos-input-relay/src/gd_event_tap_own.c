// SPDX-License-Identifier: MIT
// gd_event_tap_own.c — register current-process listen-only taps as own taps.

#include "gd_event_tap.h"

#include <CoreGraphics/CoreGraphics.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

void gd_own_tap_register_current_process(gd_own_tap_registry *reg) {
    if (!reg) return;
    uint32_t count = 0;
    if (CGGetEventTapList(0, NULL, &count) != kCGErrorSuccess ||
        count == 0 || count > 256) return;
    CGEventTapInformation *list = (CGEventTapInformation *)malloc(
        sizeof(CGEventTapInformation) * count);
    if (!list) return;
    uint32_t actual = 0;
    if (CGGetEventTapList(count, list, &actual) == kCGErrorSuccess) {
        pid_t me = getpid();
        for (uint32_t i = 0; i < actual; i++) {
            const CGEventTapInformation *t = &list[i];
            if (t->tappingProcess != me) continue;
            if (t->options != kCGEventTapOptionListenOnly) continue;
            if (t->processBeingTapped != 0) continue;
            gd_own_tap own;
            memset(&own, 0, sizeof(own));
            own.tap_id = t->eventTapID;
            own.tap_point = (int32_t)t->tapPoint;
            own.mask = (uint64_t)t->eventsOfInterest;
            own.pid = me;
            own.listen_only = 1;
            gd_own_tap_registry_add(reg, &own);
        }
    }
    free(list);
}
