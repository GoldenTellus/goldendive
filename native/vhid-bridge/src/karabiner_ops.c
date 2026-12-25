// SPDX-License-Identifier: MIT
// karabiner_ops.c — dispatch bridge requests to Karabiner v9 post/reset/status.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/bridge/SkyProHIDBridge.c.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "karabiner.h"
#include "bridge.h"

#include <string.h>
#include <unistd.h>

static int kSendPointingLocked(const SDKarabinerPointingInput *pointing) {
    if (gK.fd >= 0 && gK.connected && gK.pointing_ready) {
        if (kSendKarabinerReqLocked(SD_KARABINER_REQ_POST_POINTING_REPORT,
                                    pointing, sizeof(*pointing)) == 0) {
            gK.reports_sent++;
            return 1;
        }
        gK.reports_failed++;
        kInvalidateStreamLocked();
    } else {
        gK.reports_failed++;
    }
    return 0;
}

static int kSendKeyboardLocked(SDKarabinerKeyboardInput kbd) {
    if (gK.fd >= 0 && gK.connected && gK.kbd_ready) {
        kbd.report_id = 1;
        kbd.reserved  = 0;
        if (kSendKarabinerReqLocked(SD_KARABINER_REQ_POST_KEYBOARD_REPORT,
                                    &kbd, sizeof(kbd)) == 0) {
            gK.reports_sent++;
            return 1;
        }
        gK.reports_failed++;
        kInvalidateStreamLocked();
    } else {
        gK.reports_failed++;
    }
    return 0;
}

static int kSendResetLocked(void) {
    if (gK.fd >= 0 && gK.connected) {
        int r1 = kSendKarabinerReqLocked(SD_KARABINER_REQ_KBD_RESET, NULL, 0);
        int r2 = (r1 == 0) ? kSendKarabinerReqLocked(SD_KARABINER_REQ_POINTING_RESET, NULL, 0) : -1;
        if (r1 == 0 && r2 == 0) {
            return 1;
        }
        kInvalidateStreamLocked();
    }
    return 0;
}

static void fillReplyLocked(SDBridgeReply *rep, uint8_t ok) {
    memset(rep, 0, sizeof(*rep));
    rep->magic            = SD_BRIDGE_MAGIC;
    rep->ok               = ok;
    rep->connected        = gK.connected;
    rep->driver_activated = gK.driver_activated;
    rep->driver_connected = gK.driver_connected;
    rep->version_mismatch = gK.version_mismatch;
    rep->kbd_ready        = gK.kbd_ready;
    rep->pointing_ready   = gK.pointing_ready;
    rep->bridge_pid       = (int32_t)getpid();
    rep->reports_sent     = gK.reports_sent;
    rep->reports_failed   = gK.reports_failed;
}

void kBuildBridgeReply(SDBridgeReply *rep, uint8_t ok) {
    pthread_mutex_lock(&gK.lock);
    fillReplyLocked(rep, ok);
    pthread_mutex_unlock(&gK.lock);
}

void kHandleBridgeRequest(const SDBridgeRequest *req, SDBridgeReply *rep) {
    pthread_mutex_lock(&gK.lock);
    if (req->magic != SD_BRIDGE_MAGIC) {
        fillReplyLocked(rep, 0);
        pthread_mutex_unlock(&gK.lock);
        return;
    }

    uint8_t ok = 0;
    switch (req->op) {
        case SD_BRIDGE_OP_STATUS:
            ok = 1;
            break;
        case SD_BRIDGE_OP_POINTING:
            ok = (uint8_t)kSendPointingLocked(&req->payload.pointing);
            break;
        case SD_BRIDGE_OP_KEYBOARD:
            ok = (uint8_t)kSendKeyboardLocked(req->payload.keyboard);
            break;
        case SD_BRIDGE_OP_RESET:
            ok = (uint8_t)kSendResetLocked();
            break;
        default:
            ok = 0;
            break;
    }

    fillReplyLocked(rep, ok);
    pthread_mutex_unlock(&gK.lock);
}
