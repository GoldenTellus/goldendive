// SPDX-License-Identifier: MIT
// gd_worker_spec.c — simulate/whitelist/safety spec parsing.

#include "gd_worker.h"
#include "gd_input_filter.h"
#include "gd_sender_identity.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

typedef struct {
    char *k;
    char *v;
} kv_pair;

static long long parse_ll(const char *s, int *ok) {
    *ok = 0;
    if (!s || !*s) return 0;
    char *end = NULL;
    long long v = strtoll(s, &end, 0);
    if (!end || *end != '\0') return 0;
    *ok = 1;
    return v;
}

static double parse_double(const char *s, int *ok) {
    *ok = 0;
    if (!s || !*s) return 0;
    char *end = NULL;
    double v = strtod(s, &end);
    if (!end || *end != '\0') return 0;
    *ok = 1;
    return v;
}

static int split_kv(const char *spec, char *buf, size_t cap, kv_pair *pairs,
                    int maxpairs) {
    if (!spec || cap == 0 || strlen(spec) >= cap) return -1;
    strcpy(buf, spec);
    int n = 0;
    char *save = NULL;
    for (char *tok = strtok_r(buf, ",", &save); tok && n < maxpairs;
         tok = strtok_r(NULL, ",", &save)) {
        while (*tok == ' ' || *tok == '\t') tok++;
        char *eq = strchr(tok, '=');
        if (!eq) continue;
        *eq = '\0';
        char *val = eq + 1;
        while (*val == ' ' || *val == '\t') val++;
        pairs[n].k = tok;
        pairs[n].v = val;
        n++;
    }
    return n;
}

static const char *kv_find(const kv_pair *pairs, int n, const char *key) {
    for (int i = 0; i < n; i++) {
        if (strcmp(pairs[i].k, key) == 0) return pairs[i].v;
    }
    return NULL;
}

static int32_t parse_type_name(const char *s) {
    if (!s) return -1;
    if (strcmp(s, "keydown") == 0) return GD_EVT_KEY_DOWN;
    if (strcmp(s, "keyup") == 0) return GD_EVT_KEY_UP;
    if (strcmp(s, "flags") == 0) return GD_EVT_FLAGS_CHANGED;
    if (strcmp(s, "mousemove") == 0) return GD_EVT_MOUSE_MOVED;
    if (strcmp(s, "leftdown") == 0) return GD_EVT_LEFT_DOWN;
    if (strcmp(s, "leftup") == 0) return GD_EVT_LEFT_UP;
    if (strcmp(s, "rightdown") == 0) return GD_EVT_RIGHT_DOWN;
    if (strcmp(s, "rightup") == 0) return GD_EVT_RIGHT_UP;
    if (strcmp(s, "otherdown") == 0) return GD_EVT_OTHER_DOWN;
    if (strcmp(s, "otherup") == 0) return GD_EVT_OTHER_UP;
    if (strcmp(s, "leftdrag") == 0) return GD_EVT_LEFT_DRAGGED;
    if (strcmp(s, "rightdrag") == 0) return GD_EVT_RIGHT_DRAGGED;
    if (strcmp(s, "otherdrag") == 0) return GD_EVT_OTHER_DRAGGED;
    if (strcmp(s, "scroll") == 0) return GD_EVT_SCROLL_WHEEL;
    if (strcmp(s, "sysdef") == 0) return GD_EVT_SYSTEM_DEFINED;
    int ok = 0;
    long long v = parse_ll(s, &ok);
    return ok ? (int32_t)v : -1;
}

int gd_worker_parse_event(const char *spec, uint64_t ts_usec,
                          gd_active_event *ev, char *err, size_t errcap) {
    if (!ev) return -1;
    memset(ev, 0, sizeof(*ev));
    ev->timestamp_usec = ts_usec;
    ev->f45 = 1;
    ev->tap_id = GD_TAP_ANNOTATED;
    char buf[1024];
    kv_pair pairs[48];
    int n = split_kv(spec, buf, sizeof(buf), pairs, 48);
    if (n < 0) {
        if (err && errcap) snprintf(err, errcap, "event_spec_too_long");
        return -1;
    }
    const char *v = kv_find(pairs, n, "type");
    int32_t type = parse_type_name(v);
    if (type < 0) {
        if (err && errcap) snprintf(err, errcap, "event_type_required");
        return -1;
    }
    ev->type = type;
    int ok = 0;
    if ((v = kv_find(pairs, n, "tap"))) ev->tap_id = (int32_t)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "gen"))) ev->generation = (uint64_t)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "keycode"))) ev->keycode = (uint16_t)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "f7"))) ev->f7 = parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "f40"))) ev->f40 = parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "f41"))) ev->f41 = parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "f42"))) ev->f42 = parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "f45"))) ev->f45 = parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "f51"))) ev->f51 = parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "f87"))) ev->f87 = parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "f91"))) ev->f91 = parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "f92"))) ev->f92 = parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "f101"))) ev->f101 = parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "flags"))) ev->cg_flags = (uint64_t)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "x"))) ev->x = parse_double(v, &ok);
    if ((v = kv_find(pairs, n, "y"))) ev->y = parse_double(v, &ok);
    if ((v = kv_find(pairs, n, "scroll_dy"))) ev->scroll_dy = parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "scroll_dx"))) ev->scroll_dx = parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "hold_ms"))) ev->hold_ms = (int)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "ime"))) ev->is_ime_sender = (int)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "unicode"))) ev->is_pure_unicode = (int)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "ts_usec"))) ev->timestamp_usec = (uint64_t)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "sender_pid"))) {
        int spid = (int)parse_ll(v, &ok);
        if (ok && spid > 0) {
            ev->sender_resolved = 1;
            ev->sender.pid = (pid_t)spid;
            if ((v = kv_find(pairs, n, "sender_start_sec")))
                ev->sender.start_sec = (uint64_t)parse_ll(v, &ok);
            if ((v = kv_find(pairs, n, "sender_start_usec")))
                ev->sender.start_usec = (uint64_t)parse_ll(v, &ok);
            if ((v = kv_find(pairs, n, "sender_id")))
                snprintf(ev->sender.identifier, GD_SENDER_ID_MAX, "%s", v);
            if ((v = kv_find(pairs, n, "sender_team")))
                snprintf(ev->sender.team_id, GD_SENDER_TEAM_MAX, "%s", v);
            if ((v = kv_find(pairs, n, "sender_flags")))
                ev->sender.identity_flags = (uint32_t)parse_ll(v, &ok);
            else
                ev->sender.identity_flags = GD_IDENTITY_FLAG_VALID_SIGNATURE;
        }
    }
    return 0;
}

int gd_worker_parse_whitelist(const char *spec, gd_sender_identity *id) {
    if (!id) return -1;
    memset(id, 0, sizeof(*id));
    char buf[768];
    kv_pair pairs[24];
    int n = split_kv(spec, buf, sizeof(buf), pairs, 24);
    if (n < 0) return -1;
    int ok = 0;
    const char *v = kv_find(pairs, n, "pid");
    if (!v) return -1;
    id->pid = (pid_t)parse_ll(v, &ok);
    if (!ok || id->pid <= 0) return -1;
    if ((v = kv_find(pairs, n, "start_sec")))
        id->start_sec = (uint64_t)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "start_usec")))
        id->start_usec = (uint64_t)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "id")))
        snprintf(id->identifier, sizeof(id->identifier), "%s", v);
    if ((v = kv_find(pairs, n, "team")))
        snprintf(id->team_id, sizeof(id->team_id), "%s", v);
    uint32_t flags = GD_IDENTITY_FLAG_VALID_SIGNATURE;
    if ((v = kv_find(pairs, n, "flags"))) flags = (uint32_t)parse_ll(v, &ok);
    int require_sig = 1, require_team = 0;
    if ((v = kv_find(pairs, n, "require_sig"))) require_sig = (int)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "require_team"))) require_team = (int)parse_ll(v, &ok);
    if (require_sig) flags |= GD_SENDER_REQUIRE_VALID_SIGNATURE;
    if (require_team) flags |= GD_SENDER_REQUIRE_TEAM_ID;
    id->identity_flags = flags;
    return gd_sender_identity_valid(id) ? 0 : -1;
}

int gd_worker_add_self_whitelist(gd_active_engine *e) {
    if (!e) return -1;
    gd_sender_identity self;
    if (gd_sender_identity_query(getpid(), &self) != 0) return -1;
    if (!gd_sender_identity_valid(&self)) return -1;
    self.identity_flags |= GD_SENDER_REQUIRE_VALID_SIGNATURE;
    if (self.team_id[0] != '\0' &&
        (self.identity_flags & GD_IDENTITY_FLAG_ADHOC) == 0) {
        self.identity_flags |= GD_SENDER_REQUIRE_TEAM_ID;
    }
    return gd_active_add_sender(e, &self);
}

int gd_worker_parse_safety(const char *spec, gd_safety_input *in) {
    if (!in) return -1;
    memset(in, 0, sizeof(*in));
    in->available = 1;
    in->action_confirmed = 1;
    if (!spec || !spec[0]) return 0;
    char buf[512];
    kv_pair pairs[16];
    int n = split_kv(spec, buf, sizeof(buf), pairs, 16);
    if (n < 0) return -1;
    int ok = 0;
    const char *v;
    if ((v = kv_find(pairs, n, "available"))) in->available = (int)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "secure_input"))) in->secure_event_input = (int)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "password"))) in->focused_is_password = (int)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "secure_field"))) in->focused_is_secure_field = (int)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "locked"))) in->screen_locked = (int)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "high_risk"))) in->high_risk = (int)parse_ll(v, &ok);
    if ((v = kv_find(pairs, n, "confirmed"))) in->action_confirmed = (int)parse_ll(v, &ok);
    return 0;
}
