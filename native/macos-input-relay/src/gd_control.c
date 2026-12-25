// SPDX-License-Identifier: MIT
// gd_control.c — 0600 owner-only control socket server/client.

#include "gd_control.h"

#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/un.h>
#include <unistd.h>

struct gd_control_server {
    int fd;
    char path[256];
};

void gd_control_path_default(char *out, size_t cap, int uid) {
    if (!out || cap == 0) return;
    const char *env = getenv("GOLDENDIVE_INPUT_RELAY_SOCK");
    if (env && env[0] == '/' && strlen(env) < 100) {
        snprintf(out, cap, "%s", env);
        return;
    }
    const char *tmp = getenv("TMPDIR");
    if (!tmp || tmp[0] != '/') tmp = "/tmp";
    char cand[256];
    snprintf(cand, sizeof(cand), "%s/goldendive-input-relay-%d.sock", tmp, uid);
    if (strlen(cand) >= 100) {
        snprintf(cand, sizeof(cand), "/tmp/goldendive-input-relay-%d.sock", uid);
    }
    snprintf(out, cap, "%s", cand);
}

static int make_addr(struct sockaddr_un *addr, const char *path) {
    if (!path || path[0] != '/') return -1;
    if (strlen(path) >= sizeof(addr->sun_path)) return -1;
    memset(addr, 0, sizeof(*addr));
    addr->sun_family = AF_UNIX;
    memcpy(addr->sun_path, path, strlen(path) + 1);
    return 0;
}

int gd_control_server_open(gd_control_server **out, const char *path,
                           char *err, size_t errcap) {
    if (err && errcap) err[0] = '\0';
    if (!out || !path || path[0] != '/') {
        if (err && errcap) snprintf(err, errcap, "invalid_control_path");
        return -1;
    }
    struct sockaddr_un addr;
    if (make_addr(&addr, path) != 0) {
        if (err && errcap) snprintf(err, errcap, "control_path_too_long");
        return -1;
    }
    struct stat st;
    if (lstat(path, &st) == 0) {
        if (S_ISLNK(st.st_mode) || !S_ISSOCK(st.st_mode) ||
            st.st_uid != geteuid()) {
            if (err && errcap) snprintf(err, errcap, "control_path_rejected");
            return -1;
        }
        // Single instance: probe an existing owner socket before unlinking.
        int probe = socket(AF_UNIX, SOCK_STREAM, 0);
        if (probe >= 0) {
            struct sockaddr_un paddr;
            if (make_addr(&paddr, path) == 0) {
                struct timeval tv = {0, 100000};
                setsockopt(probe, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));
                if (connect(probe, (struct sockaddr *)&paddr,
                            sizeof(paddr)) == 0) {
                    close(probe);
                    if (err && errcap) snprintf(err, errcap, "control_in_use");
                    return -1;
                }
            }
            close(probe);
        }
        unlink(path);
    }
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) {
        if (err && errcap) snprintf(err, errcap, "control_socket_failed");
        return -1;
    }
    fcntl(fd, F_SETFD, FD_CLOEXEC);
    mode_t old = umask(0077);
    int rc = bind(fd, (struct sockaddr *)&addr, sizeof(addr));
    umask(old);
    if (rc != 0) {
        close(fd);
        if (err && errcap) snprintf(err, errcap, "control_bind_failed");
        return -1;
    }
    chmod(path, 0600);
    if (lstat(path, &st) != 0 || !S_ISSOCK(st.st_mode) ||
        (st.st_mode & 0077) != 0) {
        close(fd);
        unlink(path);
        if (err && errcap) snprintf(err, errcap, "control_mode_failed");
        return -1;
    }
    if (listen(fd, 8) != 0) {
        close(fd);
        unlink(path);
        if (err && errcap) snprintf(err, errcap, "control_listen_failed");
        return -1;
    }
    int flags = fcntl(fd, F_GETFL, 0);
    if (flags >= 0) fcntl(fd, F_SETFL, flags | O_NONBLOCK);
    gd_control_server *srv = (gd_control_server *)calloc(1, sizeof(*srv));
    if (!srv) {
        close(fd);
        unlink(path);
        if (err && errcap) snprintf(err, errcap, "control_alloc_failed");
        return -1;
    }
    srv->fd = fd;
    snprintf(srv->path, sizeof(srv->path), "%s", path);
    *out = srv;
    return 0;
}

void gd_control_server_close(gd_control_server *srv) {
    if (!srv) return;
    if (srv->fd >= 0) close(srv->fd);
    if (srv->path[0]) unlink(srv->path);
    free(srv);
}

static int extract_cmd(const char *req, char *out, size_t cap) {
    const char *p = strstr(req, "\"cmd\"");
    if (!p) return -1;
    p += 5;
    while (*p == ' ' || *p == '\t') p++;
    if (*p != ':') return -1;
    p++;
    while (*p == ' ' || *p == '\t') p++;
    if (*p != '"') return -1;
    p++;
    size_t n = 0;
    while (*p && *p != '"' && n + 1 < cap) {
        if ((unsigned char)*p < 0x20 || (unsigned char)*p > 0x7e) return -1;
        out[n++] = *p++;
    }
    if (*p != '"' || n == 0) return -1;
    out[n] = '\0';
    return 0;
}

static void send_reply(int fd, const char *body) {
    size_t len = strlen(body);
    char buf[GD_CONTROL_RESP_MAX + 2];
    if (len + 1 > sizeof(buf)) return;
    memcpy(buf, body, len);
    buf[len++] = '\n';
    size_t sent = 0;
    while (sent < len) {
        ssize_t n = write(fd, buf + sent, len - sent);
        if (n <= 0) break;
        sent += (size_t)n;
    }
}

static int dispatch(const gd_control_ops *ops, const char *cmd, char *out,
                    size_t cap, int *quit) {
    if (!ops || !cmd) return -1;
    if (strcmp(cmd, "status") == 0) {
        if (!ops->status_json) return -1;
        out[0] = '\0';
        return ops->status_json(ops->user, out, cap);
    }
    if (strcmp(cmd, "disarm") == 0) {
        return ops->disarm ? ops->disarm(ops->user) : -1;
    }
    if (strcmp(cmd, "resume") == 0) {
        return ops->resume ? ops->resume(ops->user) : -1;
    }
    if (strcmp(cmd, "reset") == 0) {
        return ops->reset ? ops->reset(ops->user) : -1;
    }
    if (strcmp(cmd, "quit") == 0) {
        if (quit) *quit = 1;
        return ops->quit ? ops->quit(ops->user) : 0;
    }
    if (strcmp(cmd, "high-risk on") == 0 || strcmp(cmd, "set-risk on") == 0) {
        return ops->set_high_risk ? ops->set_high_risk(ops->user, 1) : -1;
    }
    if (strcmp(cmd, "high-risk off") == 0 ||
        strcmp(cmd, "set-risk off") == 0) {
        return ops->set_high_risk ? ops->set_high_risk(ops->user, 0) : -1;
    }
    if (strcmp(cmd, "require-confirmation on") == 0) {
        return ops->set_require_confirmation
                   ? ops->set_require_confirmation(ops->user, 1)
                   : -1;
    }
    if (strcmp(cmd, "require-confirmation off") == 0) {
        return ops->set_require_confirmation
                   ? ops->set_require_confirmation(ops->user, 0)
                   : -1;
    }
    if (strcmp(cmd, "confirm") == 0) {
        return ops->confirm ? ops->confirm(ops->user) : -1;
    }
    return -2;
}

int gd_control_server_poll(gd_control_server *srv, const gd_control_ops *ops) {
    if (!srv || srv->fd < 0) return -1;
    int cfd = accept(srv->fd, NULL, NULL);
    if (cfd < 0) {
        return (errno == EAGAIN || errno == EWOULDBLOCK || errno == EINTR)
                   ? 0
                   : -1;
    }
    struct timeval tv = {0, 200000};
    setsockopt(cfd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
    setsockopt(cfd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));
    uid_t peer = (uid_t)-1;
    gid_t peer_gid = (gid_t)-1;
    if (getpeereid(cfd, &peer, &peer_gid) != 0 || peer != geteuid()) {
        close(cfd);
        return -1;
    }
    char req[GD_CONTROL_REQ_MAX];
    ssize_t n = read(cfd, req, sizeof(req) - 1);
    if (n <= 0) {
        close(cfd);
        return 0;
    }
    req[n] = '\0';
    char cmd[40];
    char resp[GD_CONTROL_RESP_MAX];
    int quit = 0;
    if (extract_cmd(req, cmd, sizeof(cmd)) != 0) {
        send_reply(cfd, "{\"ok\":false,\"error\":\"malformed_request\"}");
        close(cfd);
        return -1;
    }
    int rc = dispatch(ops, cmd, resp, sizeof(resp), &quit);
    if (rc == 0 && strcmp(cmd, "status") == 0) {
        send_reply(cfd, resp[0] ? resp : "{\"ok\":false,\"error\":\"empty\"}");
    } else if (rc == 0) {
        char okbuf[96];
        snprintf(okbuf, sizeof(okbuf), "{\"ok\":true,\"cmd\":\"%s\"}", cmd);
        send_reply(cfd, okbuf);
    } else if (rc == -2) {
        send_reply(cfd, "{\"ok\":false,\"error\":\"unknown_cmd\"}");
    } else {
        send_reply(cfd, "{\"ok\":false,\"error\":\"command_failed\"}");
    }
    close(cfd);
    return 0;
}

int gd_control_request(const char *path, const char *request_json, char *out,
                       size_t cap) {
    if (!path || !request_json || !out || cap == 0) return -1;
    out[0] = '\0';
    struct sockaddr_un addr;
    if (make_addr(&addr, path) != 0) return -1;
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    fcntl(fd, F_SETFD, FD_CLOEXEC);
    struct timeval tv = {2, 0};
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
    setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));
    if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        close(fd);
        return -1;
    }
    uid_t peer = (uid_t)-1;
    gid_t peer_gid = (gid_t)-1;
    if (getpeereid(fd, &peer, &peer_gid) != 0 || peer != geteuid()) {
        close(fd);
        return -1;
    }
    size_t len = strlen(request_json);
    if (len + 2 > GD_CONTROL_REQ_MAX) {
        close(fd);
        return -1;
    }
    char req[GD_CONTROL_REQ_MAX];
    memcpy(req, request_json, len);
    req[len++] = '\n';
    size_t sent = 0;
    while (sent < len) {
        ssize_t n = write(fd, req + sent, len - sent);
        if (n <= 0) {
            close(fd);
            return -1;
        }
        sent += (size_t)n;
    }
    size_t got = 0;
    while (got + 1 < cap) {
        ssize_t n = read(fd, out + got, cap - 1 - got);
        if (n <= 0) break;
        got += (size_t)n;
        if (memchr(out, '\n', got)) break;
    }
    close(fd);
    out[got] = '\0';
    while (got > 0 && (out[got - 1] == '\n' || out[got - 1] == '\r')) {
        out[--got] = '\0';
    }
    return got > 0 ? 0 : -1;
}
