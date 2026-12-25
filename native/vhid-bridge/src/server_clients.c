// SPDX-License-Identifier: MIT
// server_clients.c — peer-uid checks, client slots, and 76-byte request framing.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/bridge/SkyProHIDBridge.c.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "server_clients.h"
#include "karabiner.h"

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>

void initClients(ClientSlot *clients) {
    for (int i = 0; i < MAX_CLIENTS; i++) {
        clients[i].fd = -1;
        clients[i].rxLen = 0;
        clients[i].partialSinceMs = 0;
    }
}

void dropClient(ClientSlot *c) {
    if (c->fd >= 0) close(c->fd);
    c->fd = -1;
    c->rxLen = 0;
    c->partialSinceMs = 0;
}

void acceptClient(int listenFd, ClientSlot *clients) {
    int cfd = accept(listenFd, NULL, NULL);
    if (cfd < 0) return;
    uid_t peerUid = (uid_t)-1;
    gid_t peerGid = (gid_t)-1;
    if (getpeereid(cfd, &peerUid, &peerGid) != 0) {
        blog("rejecting bridge client: getpeereid failed: %s", strerror(errno));
        close(cfd);
        return;
    }
    if (peerUid != gAllowedUid) {
        blog("rejecting bridge client: peer uid=%u != allowed uid=%u",
             (unsigned)peerUid, (unsigned)gAllowedUid);
        close(cfd);
        return;
    }
    int flags = fcntl(cfd, F_GETFL, 0);
    if (flags >= 0) (void)fcntl(cfd, F_SETFL, flags | O_NONBLOCK);
    struct timeval tv = { 1, 0 };
    int bufSz = 65536;
    setsockopt(cfd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));
    setsockopt(cfd, SOL_SOCKET, SO_RCVBUF, &bufSz, sizeof(bufSz));
    setsockopt(cfd, SOL_SOCKET, SO_SNDBUF, &bufSz, sizeof(bufSz));
    for (int i = 0; i < MAX_CLIENTS; i++) {
        if (clients[i].fd < 0) {
            clients[i].fd = cfd;
            clients[i].rxLen = 0;
            clients[i].partialSinceMs = 0;
            return;
        }
    }
    close(cfd);
}

// Drain POLLIN before checking POLLHUP so half-closed clients don't lose buffered requests.
int serviceClient(ClientSlot *c, uint64_t nowMs) {
    for (int burst = 0; burst < 8; burst++) {
        size_t need = sizeof(SDBridgeRequest) - c->rxLen;
        ssize_t n = read(c->fd, c->rxBuf + c->rxLen, need);
        if (n < 0) {
            if (errno == EINTR) continue;
            if (errno == EAGAIN || errno == EWOULDBLOCK) break;
            return 1;
        }
        if (n == 0) return 1;
        if (c->rxLen == 0) c->partialSinceMs = nowMs;
        c->rxLen += (size_t)n;
        if (c->rxLen == sizeof(SDBridgeRequest)) {
            SDBridgeRequest req;
            memcpy(&req, c->rxBuf, sizeof(req));
            c->rxLen = 0;
            c->partialSinceMs = 0;
            SDBridgeReply rep;
            kHandleBridgeRequest(&req, &rep);
            if (writeAll(c->fd, &rep, sizeof(rep)) != 0) return 1;
        }
    }
    return 0;
}

// Evict stalled clients that dribble partial frames beyond 1.5s.
void evictStalledClient(ClientSlot *c, uint64_t nowMs) {
    if (c->fd >= 0 && c->rxLen > 0 &&
        nowMs >= c->partialSinceMs &&
        (nowMs - c->partialSinceMs) > 1500ULL) {
        dropClient(c);
    }
}
