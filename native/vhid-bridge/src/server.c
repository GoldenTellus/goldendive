// SPDX-License-Identifier: MIT
// server.c — bridge listening socket, poll loop, and lifecycle.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/bridge/SkyProHIDBridge.c.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "server_clients.h"
#include "bridge.h"
#include "karabiner.h"

#include <errno.h>
#include <poll.h>
#include <pthread.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>

#if defined(__APPLE__)
#include <pthread/qos.h>
#endif

static void generateRandomBridgeSockPath(char *out, size_t cap) {
    char uuid[37];
    generateUUIDv4(uuid);
    snprintf(out, cap, "/tmp/.%s.sock", uuid);
}

static int setupListenSocket(const char *sockPath, int *outFd) {
    struct sockaddr_un addr;
    unlink(sockPath);
    int listenFd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (listenFd < 0) {
        blog("bridge socket() failed: %s", strerror(errno));
        return -1;
    }
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    memcpy(addr.sun_path, sockPath, strlen(sockPath) + 1);
    // Create the socket node without any group/other permission window, then apply explicit owner/mode.
    mode_t oldUmask = umask(0077);
    int bindRc = bind(listenFd, (struct sockaddr *)&addr, sizeof(addr));
    int bindErr = errno;
    umask(oldUmask);
    if (bindRc < 0) {
        blog("bridge bind(%s) failed: %s", sockPath, strerror(bindErr));
        close(listenFd);
        return -1;
    }
    if (listen(listenFd, 16) < 0) {
        blog("bridge listen() failed: %s", strerror(errno));
        close(listenFd);
        unlink(sockPath);
        return -1;
    }
    if (applySocketOwnerAndMode(sockPath) != 0) {
        blog("bridge failed to secure socket %s", sockPath);
        close(listenFd);
        unlink(sockPath);
        return -1;
    }
    *outFd = listenFd;
    return 0;
}

static void runPollLoop(int listenFd) {
    ClientSlot clients[MAX_CLIENTS];
    initClients(clients);

    while (gRunning) {
        struct pollfd pfds[1 + MAX_CLIENTS];
        int slotMap[1 + MAX_CLIENTS];
        int nfds = 0;
        pfds[nfds].fd = listenFd;
        pfds[nfds].events = POLLIN;
        pfds[nfds].revents = 0;
        slotMap[nfds] = -1;
        nfds++;

        int hasPartial = 0;
        for (int i = 0; i < MAX_CLIENTS; i++) {
            if (clients[i].fd >= 0) {
                pfds[nfds].fd = clients[i].fd;
                pfds[nfds].events = POLLIN;
                pfds[nfds].revents = 0;
                slotMap[nfds] = i;
                nfds++;
                if (clients[i].rxLen > 0) hasPartial = 1;
            }
        }

        int pr = poll(pfds, (nfds_t)nfds, hasPartial ? 250 : 3000);
        if (pr < 0) {
            if (errno == EINTR) continue;
            break;
        }
        uint64_t nowMs = monotonicMs();
        if (pr > 0 && (pfds[0].revents & POLLIN)) {
            acceptClient(listenFd, clients);
        }
        for (int k = 1; k < nfds; k++) {
            int slot = slotMap[k];
            if (slot < 0 || clients[slot].fd < 0) continue;
            if (pr > 0 && (pfds[k].revents & POLLNVAL)) {
                dropClient(&clients[slot]);
                continue;
            }
            if (pr > 0 && (pfds[k].revents & POLLIN)) {
                if (serviceClient(&clients[slot], nowMs)) dropClient(&clients[slot]);
            } else if (pr > 0 && (pfds[k].revents & (POLLERR | POLLHUP))) {
                dropClient(&clients[slot]);
            }
            evictStalledClient(&clients[slot], nowMs);
        }
    }

    for (int i = 0; i < MAX_CLIENTS; i++) {
        if (clients[i].fd >= 0) close(clients[i].fd);
    }
}

int runBridgeServer(const char *bridgeSockArg, const char *endpointFile, int once) {
    struct sockaddr_un addrCheck;
    char sockBuf[sizeof(addrCheck.sun_path)];
    if (bridgeSockArg && bridgeSockArg[0]) {
        if (strlen(bridgeSockArg) >= sizeof(sockBuf)) {
            fprintf(stderr, "Bridge socket path too long: %s\n", bridgeSockArg);
            return 1;
        }
        snprintf(sockBuf, sizeof(sockBuf), "%s", bridgeSockArg);
    } else {
        cleanupStaleEndpointSocket(endpointFile);
        generateRandomBridgeSockPath(sockBuf, sizeof(sockBuf));
    }

    blog("GoldendiveHIDBridge starting (euid=%d allowed_uid=%u karabiner=%s bridge=%s endpoint=%s)",
         (int)geteuid(), (unsigned)gAllowedUid, kGetSockPath(), sockBuf,
         endpointFile ? endpointFile : "(none)");

    int listenFd = -1;
    if (setupListenSocket(sockBuf, &listenFd) != 0) return 1;
    if (publishEndpointFile(endpointFile, sockBuf) != 0) {
        blog("warning: failed to write endpoint file %s: %s", endpointFile, strerror(errno));
    }
    blog("bridge listening on %s (mode 0600, allowed uid=%u)", sockBuf, (unsigned)gAllowedUid);

    if (once) {
        fprintf(stdout, "ok: GoldendiveHIDBridge --once bridge=%s endpoint=%s\n",
                sockBuf, (endpointFile && endpointFile[0]) ? endpointFile : "(none)");
        close(listenFd);
        unlink(sockBuf);
        if (endpointFile && endpointFile[0]) unlink(endpointFile);
        return 0;
    }

    pthread_t kth;
    if (kStartThread(&kth) != 0) {
        blog("failed to start karabinerClientThread");
        close(listenFd);
        unlink(sockBuf);
        return 1;
    }
#if defined(__APPLE__)
    (void)pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
#endif

    runPollLoop(listenFd);

    blog("GoldendiveHIDBridge shutting down");
    close(listenFd);
    unlink(sockBuf);
    if (!(bridgeSockArg && bridgeSockArg[0]) && endpointFile && endpointFile[0]) {
        unlink(endpointFile);
    }
    pthread_join(kth, NULL);
    return 0;
}
