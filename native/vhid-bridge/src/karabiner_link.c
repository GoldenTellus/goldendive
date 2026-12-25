// SPDX-License-Identifier: MIT
// karabiner_link.c — Karabiner v9 framing and link-status bookkeeping.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/bridge/SkyProHIDBridge.c.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "karabiner.h"
#include "bridge.h"

#include <errno.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

KarabinerState gK = {
    .lock = PTHREAD_MUTEX_INITIALIZER,
    .fd = -1,
    .next_req_id = 1,
};

static const char *gKarabinerSockPath = SD_KARABINER_DEFAULT_SOCK;

void kSetSockPath(const char *path) {
    gKarabinerSockPath = (path && path[0]) ? path : SD_KARABINER_DEFAULT_SOCK;
}

const char *kGetSockPath(void) {
    return gKarabinerSockPath;
}

// Signal karabinerClientThread to tear down & reconnect after a write error
// without closing gKFd out from under its active poll() call.
// Must be called with gK.lock held.
void kInvalidateStreamLocked(void) {
    if (gK.fd >= 0) {
        (void)shutdown(gK.fd, SHUT_RDWR);
    }
    gK.connected = 0;
    gK.kbd_ready = 0;
    gK.pointing_ready = 0;
}

// Must be called with gK.lock held
static int kSendSimpleFrameLocked(uint8_t msgType) {
    if (gK.fd < 0) return -1;
    uint8_t frame[5];
    encodeBE32(frame, 1u);
    frame[4] = msgType;
    return writeAll(gK.fd, frame, sizeof(frame));
}

// Must be called with gK.lock held. Returns 0 on success, -1 on failure.
int kSendHeartbeatLocked(void) {
    return gK.connected ? kSendSimpleFrameLocked(SD_UDS_MSG_HEARTBEAT) : -1;
}

// Must be called with gK.lock held
static int kSendResponseLocked(uint64_t reqId, const uint8_t *data, size_t len) {
    if (gK.fd < 0 || len > 1024) return -1;
    uint8_t frame[4 + 1 + 8 + 1024];
    uint32_t bodySize = (uint32_t)(1u + 8u + len);
    encodeBE32(frame, bodySize);
    frame[4] = SD_UDS_MSG_RESPONSE;
    encodeBE64(frame + 5, reqId);
    if (len > 0 && data) memcpy(frame + 13, data, len);
    return writeAll(gK.fd, frame, 4u + bodySize);
}

// Must be called with gK.lock held
int kSendKarabinerReqLocked(uint8_t karabinerReqType, const void *payload, size_t payloadLen) {
    if (gK.fd < 0 || payloadLen > 512) return -1;
    uint64_t reqId = gK.next_req_id++;
    uint8_t frame[4 + 1 + 8 + 2 + 1 + 512];
    uint32_t bodySize = (uint32_t)(1u + 8u + 2u + 1u + payloadLen);
    encodeBE32(frame, bodySize);
    frame[4] = SD_UDS_MSG_REQUEST;
    encodeBE64(frame + 5, reqId);
    uint16_t protoVer = SD_KARABINER_CLIENT_PROTOCOL_VERSION;
    memcpy(frame + 13, &protoVer, sizeof(protoVer)); // little-endian uint16_t = 7
    frame[15] = karabinerReqType;
    if (payloadLen > 0 && payload) {
        memcpy(frame + 16, payload, payloadLen);
    }
    return writeAll(gK.fd, frame, 4u + bodySize);
}

// Must be called with gK.lock held
static void kApplyStatusPairsLocked(const uint8_t *buf, size_t len) {
    if (!buf || len == 0 || (len % 2) != 0) return;
    for (size_t i = 0; i + 1 < len; i += 2) {
        uint8_t rtype = buf[i];
        uint8_t rval  = buf[i + 1] ? 1 : 0;
        switch (rtype) {
            case SD_KARABINER_RESP_DRIVER_ACTIVATED:
                if (gK.driver_activated != rval) {
                    gK.driver_activated = rval;
                    blog("karabiner: driver_activated=%u", rval);
                }
                break;
            case SD_KARABINER_RESP_DRIVER_CONNECTED:
                if (gK.driver_connected != rval) {
                    gK.driver_connected = rval;
                    blog("karabiner: driver_connected=%u", rval);
                }
                break;
            case SD_KARABINER_RESP_DRIVER_VERSION_MISMATCHED:
                if (gK.version_mismatch != rval) {
                    gK.version_mismatch = rval;
                    blog("karabiner: driver_version_mismatched=%u", rval);
                }
                break;
            case SD_KARABINER_RESP_VIRTUAL_HID_KBD_READY:
                if (gK.kbd_ready != rval) {
                    gK.kbd_ready = rval;
                    blog("karabiner: virtual_hid_keyboard_ready=%u", rval);
                }
                break;
            case SD_KARABINER_RESP_VIRTUAL_HID_POINTING_READY:
                if (gK.pointing_ready != rval) {
                    gK.pointing_ready = rval;
                    blog("karabiner: virtual_hid_pointing_ready=%u", rval);
                }
                break;
            default:
                break;
        }
    }
}

// Must be called with gK.lock held
void kResetStateLocked(void) {
    if (gK.fd >= 0) {
        close(gK.fd);
        gK.fd = -1;
    }
    gK.connected         = 0;
    gK.driver_activated  = 0;
    gK.driver_connected  = 0;
    gK.version_mismatch  = 0;
    gK.kbd_ready         = 0;
    gK.pointing_ready    = 0;
}

// Must be called with gK.lock held. Returns 1 when the link must reconnect.
int kHandleKarabinerFrameLocked(uint8_t msgType, const uint8_t *body, uint32_t bodySize) {
    if (!body || bodySize < 1) return 0;
    int writeErr = 0;
    switch (msgType) {
        case SD_UDS_MSG_HEARTBEAT:
        case SD_UDS_MSG_HEALTH_CHECK_RESPONSE:
            break;
        case SD_UDS_MSG_HEALTH_CHECK:
            if (kSendSimpleFrameLocked(SD_UDS_MSG_HEALTH_CHECK_RESPONSE) != 0) {
                writeErr = 1;
            }
            break;
        case SD_UDS_MSG_USER_DATA:
            kApplyStatusPairsLocked(body + 1, bodySize - 1);
            break;
        case SD_UDS_MSG_REQUEST:
            if (bodySize >= 9) {
                uint64_t rid = decodeBE64(body + 1);
                kApplyStatusPairsLocked(body + 9, bodySize - 9);
                if (kSendResponseLocked(rid, NULL, 0) != 0) {
                    writeErr = 1;
                }
            }
            break;
        case SD_UDS_MSG_RESPONSE:
            if (bodySize >= 9) {
                kApplyStatusPairsLocked(body + 9, bodySize - 9);
            }
            break;
        default:
            break;
    }
    return writeErr;
}
