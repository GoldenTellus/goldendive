// SPDX-License-Identifier: MIT
// gd_runtime_query.c — OS queries: window, VHID IDs, IME, safety, permissions.

#include "gd_runtime.h"
#include "gd_compat.h"
#include "gd_event_tap.h"
#include "gd_input_filter.h"

#include <ApplicationServices/ApplicationServices.h>
#include <Carbon/Carbon.h>
#include <CoreFoundation/CoreFoundation.h>
#include <CoreGraphics/CoreGraphics.h>
#include <IOKit/IOKitLib.h>
#include <libproc.h>
#include <string.h>
#include <sys/sysctl.h>

void gd_runtime_os_version(int *major, int *minor) {
    int maj = 14, min = 0;
    char buf[64] = {0};
    size_t len = sizeof(buf) - 1;
    if (sysctlbyname("kern.osproductversion", buf, &len, NULL, 0) == 0) {
        gd_macos_version v;
        if (gd_parse_version(buf, &v) == 0) {
            maj = v.major;
            min = v.minor;
        }
    }
    if (major) *major = maj;
    if (minor) *minor = min;
}

void gd_runtime_screen_permissions(int *listen_ok, int *post_ok,
                                   int *screen_ok, int *ax_trusted) {
    if (listen_ok) *listen_ok = gd_listen_access_preflight();
    if (post_ok) *post_ok = gd_post_access_preflight();
    if (screen_ok) *screen_ok = CGPreflightScreenCaptureAccess() ? 1 : 0;
    if (ax_trusted) *ax_trusted = AXIsProcessTrusted() ? 1 : 0;
}

int gd_runtime_foreground_window(int *out_pid, int *out_window) {
    if (out_pid) *out_pid = 0;
    if (out_window) *out_window = 0;
    CFArrayRef arr = CGWindowListCopyWindowInfo(
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
        kCGNullWindowID);
    if (!arr) return -1;
    int fg_pid = 0, fg_win = 0;
    CFIndex n = CFArrayGetCount(arr);
    for (CFIndex i = 0; i < n; i++) {
        CFTypeRef item = CFArrayGetValueAtIndex(arr, i);
        if (!item || CFGetTypeID(item) != CFDictionaryGetTypeID()) continue;
        CFDictionaryRef d = (CFDictionaryRef)item;
        CFNumberRef layer = (CFNumberRef)CFDictionaryGetValue(d, kCGWindowLayer);
        int l = -1;
        if (!layer || CFGetTypeID(layer) != CFNumberGetTypeID() ||
            !CFNumberGetValue(layer, kCFNumberIntType, &l) || l != 0) {
            continue;
        }
        CFNumberRef owner = (CFNumberRef)CFDictionaryGetValue(
            d, kCGWindowOwnerPID);
        int pid = 0;
        if (!owner || CFGetTypeID(owner) != CFNumberGetTypeID() ||
            !CFNumberGetValue(owner, kCFNumberIntType, &pid) || pid <= 0) {
            continue;
        }
        CFDictionaryRef bounds =
            (CFDictionaryRef)CFDictionaryGetValue(d, kCGWindowBounds);
        if (bounds && CFGetTypeID(bounds) == CFDictionaryGetTypeID()) {
            CFNumberRef w = (CFNumberRef)CFDictionaryGetValue(bounds,
                                                              CFSTR("Width"));
            CFNumberRef h = (CFNumberRef)CFDictionaryGetValue(bounds,
                                                              CFSTR("Height"));
            double wv = 0, hv = 0;
            if ((w && CFNumberGetValue(w, kCFNumberDoubleType, &wv) && wv < 2) ||
                (h && CFNumberGetValue(h, kCFNumberDoubleType, &hv) && hv < 2)) {
                continue;
            }
        }
        CFNumberRef num =
            (CFNumberRef)CFDictionaryGetValue(d, kCGWindowNumber);
        int wid = 0;
        if (!num || CFGetTypeID(num) != CFNumberGetTypeID() ||
            !CFNumberGetValue(num, kCFNumberIntType, &wid) || wid <= 0) {
            continue;
        }
        fg_pid = pid;
        fg_win = wid;
        break;
    }
    CFRelease(arr);
    if (out_pid) *out_pid = fg_pid;
    if (out_window) *out_window = fg_win;
    return (fg_pid > 0 && fg_win > 0) ? 0 : -1;
}

int gd_runtime_query_vhid_ids(int64_t *mouse_id, int64_t *kbd_id,
                              int *mouse_known, int *kbd_known) {
    if (mouse_id) *mouse_id = 0;
    if (kbd_id) *kbd_id = 0;
    if (mouse_known) *mouse_known = 0;
    if (kbd_known) *kbd_known = 0;
    CFMutableDictionaryRef matching = IOServiceMatching("IOHIDEventService");
    if (!matching) return -1;
    io_iterator_t iter = IO_OBJECT_NULL;
    if (IOServiceGetMatchingServices(kIOMainPortDefault, matching, &iter) !=
        KERN_SUCCESS) {
        return -1;
    }
    io_object_t svc = IO_OBJECT_NULL;
    while ((svc = IOIteratorNext(iter)) != IO_OBJECT_NULL) {
        CFTypeRef sn = IORegistryEntryCreateCFProperty(
            svc, CFSTR("SerialNumber"), kCFAllocatorDefault, 0);
        if (sn && CFGetTypeID(sn) == CFStringGetTypeID()) {
            char buf[256];
            if (CFStringGetCString((CFStringRef)sn, buf, sizeof(buf),
                                   kCFStringEncodingUTF8)) {
                uint64_t entry_id = 0;
                if (IORegistryEntryGetRegistryEntryID(svc, &entry_id) ==
                        KERN_SUCCESS &&
                    entry_id) {
                    if (strstr(buf, "VirtualHIDPointing") && mouse_id &&
                        !*mouse_id) {
                        *mouse_id = (int64_t)entry_id;
                        if (mouse_known) *mouse_known = 1;
                    } else if (strstr(buf, "VirtualHIDKeyboard") && kbd_id &&
                               !*kbd_id) {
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

int gd_runtime_is_ime_sender(pid_t pid, gd_ime_cache *cache) {
    if (pid <= 0 || !cache) return 0;
    struct proc_bsdinfo bi;
    if (proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &bi, (int)sizeof(bi)) !=
        (int)sizeof(bi)) {
        return 0;
    }
    uint64_t sec = (uint64_t)bi.pbi_start_tvsec;
    uint64_t usec = (uint64_t)bi.pbi_start_tvusec;
    int cached = 0;
    if (gd_ime_cache_get(cache, pid, sec, usec, &cached)) return cached;
    char path[PROC_PIDPATHINFO_MAXSIZE];
    memset(path, 0, sizeof(path));
    int n = proc_pidpath(pid, path, sizeof(path));
    int is_ime = (n > 0) ? gd_is_input_method_path(path) : 0;
    gd_ime_cache_put(cache, pid, sec, usec, is_ime);
    return is_ime;
}

static void cfstr_dup(CFTypeRef ref, char *out, size_t cap) {
    if (!out || cap == 0) return;
    out[0] = '\0';
    if (!ref || CFGetTypeID(ref) != CFStringGetTypeID()) return;
    if (!CFStringGetCString((CFStringRef)ref, out, (CFIndex)cap,
                            kCFStringEncodingUTF8)) {
        out[0] = '\0';
    }
}

// Reads focused-element role/subrole metadata only; never kAXValueAttribute.
static int read_ax_focus(int *is_password, int *is_secure_field) {
    if (is_password) *is_password = 0;
    if (is_secure_field) *is_secure_field = 0;
    if (!AXIsProcessTrusted()) return -1;
    AXUIElementRef sys = AXUIElementCreateSystemWide();
    if (!sys) return -1;
    AXUIElementSetMessagingTimeout(sys, 0.25f);
    CFTypeRef el = NULL;
    AXError e = AXUIElementCopyAttributeValue(sys, kAXFocusedUIElementAttribute,
                                              &el);
    int rc = 0;
    if (e == kAXErrorSuccess && el &&
        CFGetTypeID(el) == AXUIElementGetTypeID()) {
        CFTypeRef role = NULL;
        CFTypeRef subrole = NULL;
        AXError re = AXUIElementCopyAttributeValue((AXUIElementRef)el,
                                                   kAXRoleAttribute, &role);
        AXUIElementCopyAttributeValue((AXUIElementRef)el, kAXSubroleAttribute,
                                      &subrole);
        if (re == kAXErrorSuccess) {
            char rbuf[64], sbuf[64];
            cfstr_dup(role, rbuf, sizeof(rbuf));
            cfstr_dup(subrole, sbuf, sizeof(sbuf));
            if (strcmp(rbuf, "AXSecureTextField") == 0 ||
                strcmp(sbuf, "AXSecureTextField") == 0 ||
                strstr(sbuf, "Secure") != NULL) {
                if (is_password) *is_password = 1;
                if (is_secure_field) *is_secure_field = 1;
            }
        } else if (re != kAXErrorNoValue) {
            rc = -1;
        }
        if (role) CFRelease(role);
        if (subrole) CFRelease(subrole);
    } else if (e != kAXErrorNoValue) {
        rc = -1;
    }
    if (el) CFRelease(el);
    CFRelease(sys);
    return rc;
}

int gd_runtime_query_os_safety(gd_active_runtime *rt, gd_safety_input *out) {
    (void)rt;
    if (!out) return -1;
    memset(out, 0, sizeof(*out));
    out->available = 1;
    // Live OS queries never fabricate confirmation; the worker control plane
    // overlays a one-shot confirmed state when the owner explicitly confirms.
    out->action_confirmed = 0;
    out->secure_event_input = IsSecureEventInputEnabled() ? 1 : 0;
    CFDictionaryRef sess = CGSessionCopyCurrentDictionary();
    if (sess) {
        CFTypeRef locked =
            CFDictionaryGetValue(sess, CFSTR("CGSSessionScreenIsLocked"));
        if (locked && CFGetTypeID(locked) == CFBooleanGetTypeID() &&
            CFBooleanGetValue((CFBooleanRef)locked)) {
            out->screen_locked = 1;
        }
        CFTypeRef on_console = CFDictionaryGetValue(sess, kCGSessionOnConsoleKey);
        if (on_console && CFGetTypeID(on_console) == CFBooleanGetTypeID() &&
            !CFBooleanGetValue((CFBooleanRef)on_console)) {
            out->screen_locked = 1;
        }
        CFRelease(sess);
    }
    int pw = 0, sf = 0;
    if (read_ax_focus(&pw, &sf) != 0) {
        out->available = 0;
    } else {
        out->focused_is_password = pw;
        out->focused_is_secure_field = sf;
    }
    return out->available ? 0 : -1;
}
