// SPDX-License-Identifier: MIT
// gd_vhid_client.c — GoldendiveHIDBridge socket client with AUTH-first framing.
//
// Copyright (c) 2026 goldendive contributors.

#include "gd_vhid_client.h"
#include "gd_vhid_internal.h"

#include <errno.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/un.h>
#include <unistd.h>

static int write_all(int fd, const void *buf, size_t len) {
    const uint8_t *p = (const uint8_t *)buf;
    size_t sent = 0;
    while (sent < len) {
        ssize_t n = write(fd, p + sent, len - sent);
        if (n < 0) {
            if (errno == EINTR) continue;
            return -1;
        }
        if (n == 0) return -1;
        sent += (size_t)n;
    }
    return 0;
}

static int read_exact(int fd, void *buf, size_t len) {
    uint8_t *p = (uint8_t *)buf;
    size_t got = 0;
    while (got < len) {
        ssize_t n = read(fd, p + got, len - got);
        if (n < 0) {
            if (errno == EINTR) continue;
            return -1;
        }
        if (n == 0) return -1;
        got += (size_t)n;
    }
    return 0;
}

static int connect_bridge(const char *sock_path, int allow_same_uid) {
    struct sockaddr_un addr;
    if (!sock_path || sock_path[0] != '/' || strlen(sock_path) >= sizeof(addr.sun_path)) {
        return -1;
    }
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    struct timeval tv = { 2, 0 };
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
    setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    memcpy(addr.sun_path, sock_path, strlen(sock_path) + 1);
    if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        close(fd);
        return -1;
    }
    uid_t peer_uid = (uid_t)-1;
    gid_t peer_gid = (gid_t)-1;
    if (getpeereid(fd, &peer_uid, &peer_gid) != 0) {
        close(fd);
        return -1;
    }
    if (peer_uid != 0 && !(allow_same_uid && peer_uid == geteuid())) {
        close(fd);
        return -1;
    }
    return fd;
}

static int bridge_auth(gd_vhid_client *c) {
    SDBridgeRequest req;
    memset(&req, 0, sizeof(req));
    req.magic = SD_BRIDGE_MAGIC;
    req.op = SD_BRIDGE_OP_AUTH;
    memcpy(req.payload.raw, c->token, SD_BRIDGE_AUTH_TOKEN_BYTES);
    SDBridgeReply rep;
    memset(&rep, 0, sizeof(rep));
    if (write_all(c->fd, &req, sizeof(req)) != 0 ||
        read_exact(c->fd, &rep, sizeof(rep)) != 0) {
        memset(&req, 0, sizeof(req));
        return -1;
    }
    memset(&req, 0, sizeof(req));
    if (rep.magic != SD_BRIDGE_MAGIC || !rep.ok) return -1;
    c->authenticated = 1;
    return 0;
}

int gd_vhid_client_open(gd_vhid_client *c, const char *manifest_path,
                        const char *override_endpoint_file,
                        const char *override_token_file, int allow_same_uid) {
    if (!c) return -1;
    memset(c, 0, sizeof(*c));
    c->fd = -1;
    char endpoint_path[GD_VHID_PATH_MAX_BYTES];
    char token_path[GD_VHID_PATH_MAX_BYTES];
    if (override_endpoint_file && override_token_file) {
        snprintf(endpoint_path, sizeof(endpoint_path), "%s", override_endpoint_file);
        snprintf(token_path, sizeof(token_path), "%s", override_token_file);
    } else if (gd_vhid_manifest_paths(manifest_path ? manifest_path : GD_VHID_MANIFEST_DEFAULT,
                                      endpoint_path, sizeof(endpoint_path),
                                      token_path, sizeof(token_path)) != 0) {
        return -1;
    }
    if (gd_vhid_load_token(token_path, c->token) != 0) return -1;
    char sock[128];
    int n = gd_vhid_read_private_file(endpoint_path, sock, sizeof(sock), 127);
    if (n <= 1 || sock[0] != '/') {
        memset(c->token, 0, sizeof(c->token));
        return -1;
    }
    snprintf(c->sock_path, sizeof(c->sock_path), "%s", sock);
    c->fd = connect_bridge(c->sock_path, allow_same_uid);
    if (c->fd < 0) {
        memset(c->token, 0, sizeof(c->token));
        return -1;
    }
    if (bridge_auth(c) != 0) {
        gd_vhid_client_close(c);
        return -1;
    }
    return 0;
}

int gd_vhid_client_request(gd_vhid_client *c, const SDBridgeRequest *req,
                           SDBridgeReply *out_reply) {
    if (!c || c->fd < 0 || !c->authenticated || !req) return -1;
    SDBridgeReply rep;
    memset(&rep, 0, sizeof(rep));
    if (write_all(c->fd, req, sizeof(*req)) != 0 ||
        read_exact(c->fd, &rep, sizeof(rep)) != 0) {
        return -1;
    }
    if (rep.magic != SD_BRIDGE_MAGIC) return -1;
    c->last_reply = rep;
    if (out_reply) *out_reply = rep;
    return rep.ok ? 0 : -2;
}

int gd_vhid_client_status(gd_vhid_client *c, SDBridgeReply *out_reply) {
    SDBridgeRequest req;
    memset(&req, 0, sizeof(req));
    req.magic = SD_BRIDGE_MAGIC;
    req.op = SD_BRIDGE_OP_STATUS;
    return gd_vhid_client_request(c, &req, out_reply);
}

int gd_vhid_client_pointing(gd_vhid_client *c, uint32_t buttons, int8_t dx,
                            int8_t dy, int8_t wheel_y, int8_t wheel_x,
                            SDBridgeReply *out_reply) {
    SDBridgeRequest req;
    memset(&req, 0, sizeof(req));
    req.magic = SD_BRIDGE_MAGIC;
    req.op = SD_BRIDGE_OP_POINTING;
    req.payload.pointing.buttons = buttons;
    req.payload.pointing.x = dx;
    req.payload.pointing.y = dy;
    req.payload.pointing.vertical_wheel = wheel_y;
    req.payload.pointing.horizontal_wheel = wheel_x;
    return gd_vhid_client_request(c, &req, out_reply);
}

int gd_vhid_client_keyboard(gd_vhid_client *c, uint8_t modifiers,
                            const uint8_t keys6[6], SDBridgeReply *out_reply) {
    SDBridgeRequest req;
    memset(&req, 0, sizeof(req));
    req.magic = SD_BRIDGE_MAGIC;
    req.op = SD_BRIDGE_OP_KEYBOARD;
    req.payload.keyboard.report_id = 1;
    req.payload.keyboard.modifiers = modifiers;
    req.payload.keyboard.reserved = 0;
    if (keys6) memcpy(req.payload.keyboard.keys, keys6, 6);
    return gd_vhid_client_request(c, &req, out_reply);
}

int gd_vhid_client_reset(gd_vhid_client *c, SDBridgeReply *out_reply) {
    SDBridgeRequest req;
    memset(&req, 0, sizeof(req));
    req.magic = SD_BRIDGE_MAGIC;
    req.op = SD_BRIDGE_OP_RESET;
    return gd_vhid_client_request(c, &req, out_reply);
}

void gd_vhid_client_close(gd_vhid_client *c) {
    if (!c) return;
    if (c->fd >= 0) close(c->fd);
    c->fd = -1;
    c->authenticated = 0;
    memset(c->token, 0, sizeof(c->token));
}
