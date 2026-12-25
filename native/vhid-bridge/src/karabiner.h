// SPDX-License-Identifier: MIT
// karabiner.h — internal state and framing API for the Karabiner v9 link.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/bridge/SkyProHIDBridge.c.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#ifndef GOLDENDIVE_KARABINER_H
#define GOLDENDIVE_KARABINER_H

#include "../include/goldendive_vhid_proto.h"

#include <pthread.h>
#include <stddef.h>
#include <stdint.h>

typedef struct {
    pthread_mutex_t lock;
    int             fd;
    uint64_t        next_req_id;
    uint8_t         connected;
    uint8_t         driver_activated;
    uint8_t         driver_connected;
    uint8_t         version_mismatch;
    uint8_t         kbd_ready;
    uint8_t         pointing_ready;
    uint64_t        reports_sent;
    uint64_t        reports_failed;
} KarabinerState;

extern KarabinerState gK;

void kSetSockPath(const char *path);
const char *kGetSockPath(void);

int kConnectToKarabiner(void);
int kSendKarabinerReqLocked(uint8_t karabinerReqType, const void *payload, size_t payloadLen);
int kSendInitializeRequestsLocked(void);
int kSendHeartbeatLocked(void);
int kHandleKarabinerFrameLocked(uint8_t msgType, const uint8_t *body, uint32_t bodySize);
void kResetStateLocked(void);
void kInvalidateStreamLocked(void);
void kHandleBridgeRequest(const SDBridgeRequest *req, SDBridgeReply *rep);
void kBuildBridgeReply(SDBridgeReply *rep, uint8_t ok);
int kStartThread(pthread_t *out);

#endif // GOLDENDIVE_KARABINER_H
