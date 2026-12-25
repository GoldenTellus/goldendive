// SPDX-License-Identifier: MIT
// server_clients.h — bounded bridge client slots and framing helpers.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/bridge/SkyProHIDBridge.c.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#ifndef GOLDENDIVE_SERVER_CLIENTS_H
#define GOLDENDIVE_SERVER_CLIENTS_H

#include "bridge.h"

#include <stdint.h>

enum { MAX_CLIENTS = 16 };

typedef struct {
    int      fd;
    uid_t    peerUid;
    int      authenticated;
    uint8_t  rxBuf[sizeof(SDBridgeRequest)];
    size_t   rxLen;
    uint64_t partialSinceMs;
} ClientSlot;

void initClients(ClientSlot *clients);
void dropClient(ClientSlot *c);
void acceptClient(int listenFd, ClientSlot *clients);
int serviceClient(ClientSlot *c, uint64_t nowMs);
void evictStalledClient(ClientSlot *c, uint64_t nowMs);

#endif // GOLDENDIVE_SERVER_CLIENTS_H
