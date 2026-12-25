// SPDX-License-Identifier: MIT
// probe_common.c — CLI parsing, JSON escaping, bridge/IOKit status.

#include "probe_common.h"
#include "gd_event_tap.h"

#include <CoreFoundation/CoreFoundation.h>
#include <IOKit/IOKitLib.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

uint64_t probe_now_usec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000ULL + (uint64_t)(ts.tv_nsec / 1000);
}

const char *probe_arg(int argc, char **argv, const char *name) {
    size_t nlen = strlen(name);
    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], name) == 0) {
            if (i + 1 < argc) return argv[i + 1];
            return NULL;
        }
        if (strncmp(argv[i], name, nlen) == 0 && argv[i][nlen] == '=') {
            return argv[i] + nlen + 1;
        }
    }
    return NULL;
}

int probe_flag(int argc, char **argv, const char *name) {
    size_t nlen = strlen(name);
    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], name) == 0) return 1;
        if (strncmp(argv[i], name, nlen) == 0 && argv[i][nlen] == '=') return 1;
    }
    return 0;
}

long long probe_arg_ll(int argc, char **argv, const char *name, long long def) {
    const char *v = probe_arg(argc, argv, name);
    if (!v || !v[0]) return def;
    char *end = NULL;
    long long n = strtoll(v, &end, 0);
    if (!end || *end != '\0') return def;
    return n;
}

void probe_opts_from_args(int argc, char **argv, probe_opts *opts) {
    memset(opts, 0, sizeof(*opts));
    opts->manifest = probe_arg(argc, argv, "--manifest");
    opts->endpoint_override = probe_arg(argc, argv, "--endpoint-file");
    opts->token_override = probe_arg(argc, argv, "--token-file");
    opts->allow_same_uid = probe_flag(argc, argv, "--allow-same-uid");
}

void probe_json_string(FILE *out, const char *s) {
    if (!s) {
        fputs("null", out);
        return;
    }
    fputc('"', out);
    for (const unsigned char *p = (const unsigned char *)s; *p; p++) {
        switch (*p) {
            case '"': fputs("\\\"", out); break;
            case '\\': fputs("\\\\", out); break;
            case '\n': fputs("\\n", out); break;
            case '\r': fputs("\\r", out); break;
            case '\t': fputs("\\t", out); break;
            default:
                if (*p < 0x20) fprintf(out, "\\u%04x", *p);
                else fputc(*p, out);
                break;
        }
    }
    fputc('"', out);
}

void probe_json_bool(FILE *out, int v) {
    fputs(v ? "true" : "false", out);
}

int probe_query_vhid_dev_ids(int64_t *mouse_id, int64_t *kbd_id, int *mouse_known,
                             int *kbd_known) {
    if (mouse_id) *mouse_id = 0;
    if (kbd_id) *kbd_id = 0;
    if (mouse_known) *mouse_known = 0;
    if (kbd_known) *kbd_known = 0;
    CFMutableDictionaryRef matching = IOServiceMatching("IOHIDEventService");
    if (!matching) return -1;
    io_iterator_t iter = IO_OBJECT_NULL;
    if (IOServiceGetMatchingServices(kIOMainPortDefault, matching, &iter) != KERN_SUCCESS) {
        return -1;
    }
    io_object_t svc = IO_OBJECT_NULL;
    while ((svc = IOIteratorNext(iter)) != IO_OBJECT_NULL) {
        CFTypeRef sn = IORegistryEntryCreateCFProperty(svc, CFSTR("SerialNumber"),
                                                       kCFAllocatorDefault, 0);
        if (sn && CFGetTypeID(sn) == CFStringGetTypeID()) {
            char buf[256];
            if (CFStringGetCString((CFStringRef)sn, buf, sizeof(buf), kCFStringEncodingUTF8)) {
                uint64_t entry_id = 0;
                if (IORegistryEntryGetRegistryEntryID(svc, &entry_id) == KERN_SUCCESS && entry_id) {
                    if (strstr(buf, "VirtualHIDPointing") && mouse_id && !*mouse_id) {
                        *mouse_id = (int64_t)entry_id;
                        if (mouse_known) *mouse_known = 1;
                    } else if (strstr(buf, "VirtualHIDKeyboard") && kbd_id && !*kbd_id) {
                        *kbd_id = (int64_t)entry_id;
                        if (kbd_known) *kbd_known = 1;
                    }
                }
            }
        }
        if (sn) CFRelease(sn);
        IOObjectRelease(svc);
    }
    IOObjectRelease(iter);
    return 0;
}

static void fill_status_from_reply(probe_bridge_status *st, const SDBridgeReply *rep) {
    st->bridge_ok = 1;
    st->connected = rep->connected ? 1 : 0;
    st->driver_activated = rep->driver_activated ? 1 : 0;
    st->driver_connected = rep->driver_connected ? 1 : 0;
    st->kbd_ready = rep->kbd_ready ? 1 : 0;
    st->pointing_ready = rep->pointing_ready ? 1 : 0;
    st->version_mismatch = rep->version_mismatch ? 1 : 0;
    st->bridge_pid = rep->bridge_pid;
    st->reports_sent = rep->reports_sent;
    st->reports_failed = rep->reports_failed;
}

int probe_bridge_status_query(const probe_opts *opts, probe_bridge_status *st) {
    memset(st, 0, sizeof(*st));
    const char *manifest = opts->manifest ? opts->manifest : GD_VHID_MANIFEST_DEFAULT;
    if (opts->endpoint_override && opts->token_override) {
        snprintf(st->endpoint_file, sizeof(st->endpoint_file), "%s", opts->endpoint_override);
        snprintf(st->token_file, sizeof(st->token_file), "%s", opts->token_override);
        st->manifest_ok = 1;
    } else if (gd_vhid_manifest_paths(manifest, st->endpoint_file,
                                      sizeof(st->endpoint_file), st->token_file,
                                      sizeof(st->token_file)) == 0) {
        st->manifest_ok = 1;
    } else {
        snprintf(st->detail, sizeof(st->detail), "manifest_unreadable");
        return -1;
    }
    gd_vhid_client c;
    if (gd_vhid_client_open(&c, manifest, opts->endpoint_override,
                            opts->token_override, opts->allow_same_uid) != 0) {
        snprintf(st->detail, sizeof(st->detail), "bridge_open_or_auth_failed");
        return -1;
    }
    st->bridge_open = 1;
    SDBridgeReply rep;
    int rc = gd_vhid_client_status(&c, &rep);
    gd_vhid_client_close(&c);
    if (rc != 0) {
        snprintf(st->detail, sizeof(st->detail), "status_request_failed");
        return -1;
    }
    fill_status_from_reply(st, &rep);
    probe_query_vhid_dev_ids(&st->vhid_mouse_dev_id, &st->vhid_kbd_dev_id,
                             NULL, NULL);
    return 0;
}

void probe_bridge_status_json(FILE *out, const probe_bridge_status *st) {
    fputs("{", out);
    fputs("\"manifest_ok\":", out); probe_json_bool(out, st->manifest_ok);
    fputs(",\"bridge_open\":", out); probe_json_bool(out, st->bridge_open);
    fputs(",\"bridge_ok\":", out); probe_json_bool(out, st->bridge_ok);
    fputs(",\"connected\":", out); probe_json_bool(out, st->connected);
    fputs(",\"driver_activated\":", out); probe_json_bool(out, st->driver_activated);
    fputs(",\"driver_connected\":", out); probe_json_bool(out, st->driver_connected);
    fputs(",\"kbd_ready\":", out); probe_json_bool(out, st->kbd_ready);
    fputs(",\"pointing_ready\":", out); probe_json_bool(out, st->pointing_ready);
    fputs(",\"version_mismatch\":", out); probe_json_bool(out, st->version_mismatch);
    fprintf(out, ",\"bridge_pid\":%d", st->bridge_pid);
    fprintf(out, ",\"reports_sent\":%llu,\"reports_failed\":%llu",
            (unsigned long long)st->reports_sent,
            (unsigned long long)st->reports_failed);
    fprintf(out, ",\"vhid_mouse_dev_id\":%lld,\"vhid_kbd_dev_id\":%lld",
            (long long)st->vhid_mouse_dev_id, (long long)st->vhid_kbd_dev_id);
    fputs(",\"endpoint_file\":", out); probe_json_string(out, st->endpoint_file);
    fputs(",\"token_file\":", out); probe_json_string(out, st->token_file);
    fputs(",\"detail\":", out); probe_json_string(out, st->detail);
    fputs("}", out);
}
