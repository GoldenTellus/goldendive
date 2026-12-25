// SPDX-License-Identifier: MIT
// bridge.h — shared declarations for GoldendiveHIDBridge modules.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/bridge/SkyProHIDBridge.c.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#ifndef GOLDENDIVE_BRIDGE_H
#define GOLDENDIVE_BRIDGE_H

#include "../include/goldendive_vhid_proto.h"

#include <signal.h>
#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>

extern volatile sig_atomic_t gRunning;

// Only this uid may connect to the bridge socket and read the endpoint file.
extern uid_t gAllowedUid;
extern gid_t gAllowedGid; // (gid_t)-1 = keep existing gid

extern char gLogPath[512];

// Request-level bridge token (64 hex chars on disk -> 32 raw bytes in memory).
extern uint8_t gAuthToken[SD_BRIDGE_AUTH_TOKEN_BYTES];
extern int gAuthTokenSet;
int initAuthToken(const char *path);
int bridgeVerifyAuthToken(const void *candidate, size_t candidateLen);
int bridgeAuthPayloadTailEmpty(const uint8_t raw[68]);

void blog(const char *fmt, ...) __attribute__((format(printf, 1, 2)));
uint64_t monotonicMs(void);
void ensureParentDir(const char *filePath, mode_t mode);
void generateUUIDv4(char out[37]);
void initLogPath(const char *logPathArg);

int writeAll(int fd, const void *buf, size_t len);
int readExact(int fd, void *buf, size_t len);
void encodeBE32(uint8_t out[4], uint32_t v);
uint32_t decodeBE32(const uint8_t in[4]);
void encodeBE64(uint8_t out[8], uint64_t v);
uint64_t decodeBE64(const uint8_t in[8]);

void initAllowedIdentity(int hasExplicitUid, uid_t allowedUid);
int applySocketOwnerAndMode(const char *path);
int publishEndpointFile(const char *endpointFile, const char *sockPath);
void cleanupStaleEndpointSocket(const char *endpointFile);
int isValidEndpointSocketPath(const char *s);

int runBridgeServer(const char *bridgeSockArg, const char *endpointFile, int once);

#endif // GOLDENDIVE_BRIDGE_H
