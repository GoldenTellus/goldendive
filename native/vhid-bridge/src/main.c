// SPDX-License-Identifier: MIT
// main.c — GoldendiveHIDBridge CLI parsing and startup.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/bridge/SkyProHIDBridge.c.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "bridge.h"
#include "karabiner.h"

#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

volatile sig_atomic_t gRunning = 1;

static void handleSignal(int sig) {
    (void)sig;
    gRunning = 0;
}

static void printUsage(const char *argv0) {
    fprintf(stderr,
            "Usage: %s [--karabiner-sock PATH] [--bridge-sock PATH] [--endpoint-file PATH] "
            "[--auth-token-file PATH] [--log PATH] [--allow-uid UID] [--once]\n",
            argv0);
}

int main(int argc, char **argv) {
    const char *bridgeSockArg = NULL;
    const char *endpointFilePath = NULL;
    const char *logPathArg = NULL;
    const char *karabinerSockPath = NULL;
    const char *authTokenFilePath = NULL;
    int allowUidSet = 0;
    uid_t allowUid = 0;
    int once = 0;

    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--karabiner-sock") == 0 && i + 1 < argc) {
            karabinerSockPath = argv[++i];
        } else if (strcmp(argv[i], "--bridge-sock") == 0 && i + 1 < argc) {
            bridgeSockArg = argv[++i];
        } else if (strcmp(argv[i], "--endpoint-file") == 0 && i + 1 < argc) {
            endpointFilePath = argv[++i];
        } else if (strcmp(argv[i], "--auth-token-file") == 0 && i + 1 < argc) {
            authTokenFilePath = argv[++i];
        } else if (strcmp(argv[i], "--log") == 0 && i + 1 < argc) {
            logPathArg = argv[++i];
        } else if (strcmp(argv[i], "--allow-uid") == 0) {
            if (i + 1 >= argc) {
                fprintf(stderr, "--allow-uid requires a numeric uid\n");
                return 1;
            }
            const char *val = argv[++i];
            if (val[0] == '\0' || strspn(val, "0123456789") != strlen(val)) {
                fprintf(stderr, "Invalid --allow-uid value: %s\n", val);
                return 1;
            }
            errno = 0;
            char *end = NULL;
            unsigned long long v = strtoull(val, &end, 10);
            if (errno != 0 || end == val || *end != '\0' || v >= 0xFFFFFFFFULL) {
                fprintf(stderr, "Invalid --allow-uid value: %s\n", val);
                return 1;
            }
            allowUid = (uid_t)v;
            allowUidSet = 1;
        } else if (strcmp(argv[i], "--once") == 0) {
            once = 1;
        } else if (strcmp(argv[i], "--help") == 0 || strcmp(argv[i], "-h") == 0) {
            printUsage(argv[0]);
            return 0;
        } else {
            fprintf(stderr, "Unknown option: %s\n", argv[i]);
            printUsage(argv[0]);
            return 1;
        }
    }

    kSetSockPath(karabinerSockPath);
    initAllowedIdentity(allowUidSet, allowUid);
    initLogPath(logPathArg);
    if (initAuthToken(authTokenFilePath) != 0) return 1;

    signal(SIGPIPE, SIG_IGN);
    signal(SIGINT, handleSignal);
    signal(SIGTERM, handleSignal);

    return runBridgeServer(bridgeSockArg, endpointFilePath, once);
}
