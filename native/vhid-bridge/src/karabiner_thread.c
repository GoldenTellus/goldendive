// SPDX-License-Identifier: MIT
// karabiner_thread.c — persistent Karabiner daemon session with 5s heartbeat.
//
// Ported/adapted from Skypro v0.0.6 (155208f) src/bridge/SkyProHIDBridge.c.
// Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
// Modifications Copyright (c) 2026 goldendive contributors.

#include "karabiner.h"
#include "bridge.h"

#include <errno.h>
#include <poll.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/un.h>
#include <unistd.h>

int kConnectToKarabiner(void) {
    struct sockaddr_un addr;
    const char *sockPath = kGetSockPath();
    if (strlen(sockPath) >= sizeof(addr.sun_path)) {
        errno = ENAMETOOLONG;
        return -1;
    }

    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return -1;

    struct timeval tv;
    tv.tv_sec = 5;
    tv.tv_usec = 0;
    setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));

    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    memcpy(addr.sun_path, sockPath, strlen(sockPath) + 1);

    if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) < 0) {
        int saved = errno;
        close(fd);
        errno = saved;
        return -1;
    }
    return fd;
}

// Must be called with gK.lock held. Returns 0 on success, -1 on failure.
int kSendInitializeRequestsLocked(void) {
    SDKarabinerKbdParams kparams;
    kparams.vendor_id    = 0x16c0ULL;
    kparams.product_id   = 0x27dbULL;
    kparams.country_code = 33ULL; // US

    if (kSendKarabinerReqLocked(SD_KARABINER_REQ_KBD_INITIALIZE, &kparams, sizeof(kparams)) != 0) {
        return -1;
    }
    if (kSendKarabinerReqLocked(SD_KARABINER_REQ_POINTING_INITIALIZE, NULL, 0) != 0) {
        return -1;
    }
    return 0;
}

static void *karabinerClientThread(void *arg) {
    (void)arg;
    uint64_t lastConnectErrLogMs = 0;

    while (gRunning) {
        int fd = kConnectToKarabiner();
        if (fd < 0) {
            uint64_t now = monotonicMs();
            if (now - lastConnectErrLogMs >= 10000) {
                lastConnectErrLogMs = now;
                blog("waiting for Karabiner daemon (%s): %s", kGetSockPath(), strerror(errno));
            }
            for (int i = 0; i < 10 && gRunning; i++) usleep(100000);
            continue;
        }

        blog("connected to Karabiner daemon: %s", kGetSockPath());

        pthread_mutex_lock(&gK.lock);
        gK.fd = fd;
        gK.connected = 1;
        if (kSendInitializeRequestsLocked() != 0) {
            blog("failed to send initialize requests to Karabiner daemon");
            kResetStateLocked();
            pthread_mutex_unlock(&gK.lock);
            usleep(500000);
            continue;
        }
        pthread_mutex_unlock(&gK.lock);

        uint64_t lastHeartbeatMs = monotonicMs();

        while (gRunning) {
            struct pollfd pfd;
            pfd.fd = fd;
            pfd.events = POLLIN;
            pfd.revents = 0;

            int pr = poll(&pfd, 1, 5000);
            if (pr < 0) {
                if (errno == EINTR) continue;
                break;
            }

            uint64_t now = monotonicMs();
            if (now - lastHeartbeatMs >= 5000) {
                lastHeartbeatMs = now;
                pthread_mutex_lock(&gK.lock);
                int hbrc = kSendHeartbeatLocked();
                pthread_mutex_unlock(&gK.lock);
                if (hbrc != 0) {
                    blog("karabiner heartbeat send failed");
                    break;
                }
            }

            if (pr == 0) continue;
            if (pfd.revents & POLLNVAL) {
                blog("karabiner socket invalid fd");
                break;
            }
            if (!(pfd.revents & POLLIN)) {
                if (pfd.revents & (POLLERR | POLLHUP)) {
                    blog("karabiner socket closed (revents=0x%x)", pfd.revents);
                    break;
                }
                continue;
            }

            uint8_t hdr[4];
            int rr = readExact(fd, hdr, sizeof(hdr));
            if (rr <= 0) {
                blog("karabiner socket EOF/read error (%d)", rr);
                break;
            }
            uint32_t bodySize = decodeBE32(hdr);
            if (bodySize == 0 || bodySize > 4096) {
                blog("karabiner invalid frame body_size=%u", bodySize);
                break;
            }

            uint8_t body[4096];
            rr = readExact(fd, body, bodySize);
            if (rr <= 0) {
                blog("karabiner frame body read failed");
                break;
            }

            uint8_t msgType = body[0];
            pthread_mutex_lock(&gK.lock);
            int writeErr = kHandleKarabinerFrameLocked(msgType, body, bodySize);
            pthread_mutex_unlock(&gK.lock);
            if (writeErr) {
                blog("karabiner reply write failed; reconnecting");
                break;
            }
        }

        pthread_mutex_lock(&gK.lock);
        kResetStateLocked();
        pthread_mutex_unlock(&gK.lock);
        blog("disconnected from Karabiner daemon; retrying in 1s");
        for (int i = 0; i < 10 && gRunning; i++) usleep(100000);
    }

    return NULL;
}

int kStartThread(pthread_t *out) {
    return pthread_create(out, NULL, karabinerClientThread, NULL);
}
