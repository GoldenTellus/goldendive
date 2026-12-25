// SPDX-License-Identifier: MIT
// gd_skylight.c — dlsym SkyLight/SLPS injection with graceful failure.

#include "gd_skylight.h"

#include <dlfcn.h>
#include <objc/message.h>
#include <objc/runtime.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

typedef void (*post_to_pid_fn)(pid_t, CGEventRef);
typedef void (*set_auth_fn)(CGEventRef, void *);
typedef void (*set_window_loc_fn)(CGEventRef, double, double);
typedef int32_t (*post_record_fn)(const void *, const void *);
typedef uint32_t (*main_conn_fn)(void);
typedef int32_t (*window_owner_fn)(uint32_t, uint32_t, uint32_t *);
typedef int32_t (*connection_psn_fn)(uint32_t, void *);
typedef void *(*msg_send_fn)(Class, SEL, void *, pid_t, int32_t);

static pthread_once_t g_once = PTHREAD_ONCE_INIT;
static int g_loaded = 0;
static gd_skylight_symbols g_syms;
static char g_status[128] = "missing:SkyLight";

static post_to_pid_fn g_post = NULL;
static set_auth_fn g_set_auth = NULL;
static set_window_loc_fn g_set_window_loc = NULL;
static post_record_fn g_post_record = NULL;
static main_conn_fn g_main_conn = NULL;
static window_owner_fn g_window_owner = NULL;
static connection_psn_fn g_connection_psn = NULL;
static msg_send_fn g_msg_send = NULL;
static Class g_auth_class = Nil;

static void *dy(const char *name) {
    return dlsym(RTLD_DEFAULT, name);
}

static void load_once(void) {
    void *h = dlopen("/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight",
                     RTLD_NOW);
    if (!h) return;
    g_loaded = 1;
    g_post = (post_to_pid_fn)dy("SLEventPostToPid");
    g_set_auth = (set_auth_fn)dy("SLEventSetAuthenticationMessage");
    g_set_window_loc = (set_window_loc_fn)dy("CGEventSetWindowLocation");
    g_post_record = (post_record_fn)dy("SLPSPostEventRecordTo");
    g_main_conn = (main_conn_fn)dy("CGSMainConnectionID");
    g_window_owner = (window_owner_fn)dy("SLSGetWindowOwner");
    g_connection_psn = (connection_psn_fn)dy("SLSGetConnectionPSN");
    g_msg_send = (msg_send_fn)dy("objc_msgSend");
    g_auth_class = objc_getClass("SLSEventAuthenticationMessage");

    memset(&g_syms, 0, sizeof(g_syms));
    g_syms.post_to_pid = g_post != NULL;
    g_syms.set_auth = g_set_auth != NULL;
    g_syms.post_record = g_post_record != NULL;
    g_syms.window_owner = g_window_owner != NULL;
    g_syms.connection_psn = g_connection_psn != NULL;
    g_syms.main_connection = g_main_conn != NULL;
    g_syms.auth_class = g_auth_class != Nil;
    if (!g_post) {
        snprintf(g_status, sizeof(g_status), "missing:SLEventPostToPid");
    } else {
        snprintf(g_status, sizeof(g_status), "available(post=%d auth=%d slps=%d)",
                 g_syms.post_to_pid, g_syms.set_auth && g_syms.auth_class,
                 g_syms.post_record);
    }
}

int gd_skylight_init(gd_skylight_symbols *out_symbols) {
    pthread_once(&g_once, load_once);
    if (out_symbols) *out_symbols = g_syms;
    return g_loaded ? 0 : -1;
}

int gd_skylight_available(void) {
    pthread_once(&g_once, load_once);
    return g_post != NULL ? 1 : 0;
}

const char *gd_skylight_status_text(void) {
    pthread_once(&g_once, load_once);
    return g_status;
}

static void *event_record_ptr(CGEventRef ev) {
    uint8_t *base = (uint8_t *)(uintptr_t)ev;
    const int offsets[3] = { 24, 32, 16 };
    for (int i = 0; i < 3; i++) {
        void *p = NULL;
        memcpy(&p, base + offsets[i], sizeof(p));
        if (p) return p;
    }
    return NULL;
}

static int attach_auth(CGEventRef ev, pid_t pid) {
    if (!g_set_auth || !g_auth_class || !g_msg_send) return 0;
    SEL sel = sel_registerName("messageWithEventRecord:pid:version:");
    if (!class_respondsToSelector((Class)g_auth_class, sel)) return 0;
    void *record = event_record_ptr(ev);
    if (!record) return 0;
    void *msg = g_msg_send((Class)g_auth_class, sel, record, pid, 0);
    if (!msg) return 0;
    g_set_auth(ev, msg);
    return 1;
}

int gd_skylight_post_event(CGEventRef ev, pid_t pid, int keyboard,
                           int *out_auth_attached) {
    pthread_once(&g_once, load_once);
    if (out_auth_attached) *out_auth_attached = 0;
    if (!g_post) return -1;
    if (keyboard) {
        int a = attach_auth(ev, pid);
        if (out_auth_attached) *out_auth_attached = a;
    }
    g_post(pid, ev);
    return 0;
}

int gd_skylight_set_window_location(CGEventRef ev, CGPoint pt) {
    pthread_once(&g_once, load_once);
    if (!g_set_window_loc) return -1;
    g_set_window_loc(ev, pt.x, pt.y);
    return 0;
}

static int get_psn(uint32_t window_id, uint32_t psn[2]) {
    pthread_once(&g_once, load_once);
    if (!g_main_conn || !g_window_owner || !g_connection_psn) return -1;
    uint32_t owner = 0;
    if (g_window_owner(g_main_conn(), window_id, &owner) != 0 || owner == 0) return -2;
    psn[0] = 0;
    psn[1] = 0;
    if (g_connection_psn(owner, psn) != 0) return -3;
    return 0;
}

static int post_record(uint32_t window_id, const uint8_t rec[0xF8]) {
    pthread_once(&g_once, load_once);
    if (!g_post_record) return -1;
    uint32_t psn[2];
    if (get_psn(window_id, psn) != 0) return -2;
    return g_post_record(psn, rec);
}

int gd_skylight_post_activation(pid_t pid, uint32_t window_id, int active) {
    (void)pid;
    uint8_t rec[0xF8];
    memset(rec, 0, sizeof(rec));
    rec[0x04] = 0xF8;
    rec[0x08] = 0x0D; // NSEventTypeAppKitDefined
    for (int i = 0; i < 4; i++) rec[0x3C + i] = (uint8_t)((window_id >> (8 * i)) & 0xFF);
    rec[0x8A] = active ? 0x01 : 0x02;
    return post_record(window_id, rec);
}

int gd_skylight_make_key(pid_t pid, uint32_t window_id) {
    if (gd_skylight_post_activation(pid, window_id, 1) != 0) return -1;
    usleep(120000);
    int ok = 0;
    for (int k = 0; k < 2; k++) {
        uint8_t rec[0xF8];
        memset(rec, 0, sizeof(rec));
        rec[0x04] = 0xF8;
        rec[0x08] = (uint8_t)(k == 0 ? 0x01 : 0x02);
        rec[0x3A] = 0x10;
        memset(&rec[0x20], 0xFF, 0x10);
        for (int i = 0; i < 4; i++) rec[0x3C + i] = (uint8_t)((window_id >> (8 * i)) & 0xFF);
        if (post_record(window_id, rec) != 0) ok = -1;
    }
    return ok;
}
