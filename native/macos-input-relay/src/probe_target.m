// SPDX-License-Identifier: MIT
// probe_target.m — disposable AppKit target window for the visibility probe.
// Logs only event type/keycode/coordinates/window id; never characters/text.

#import <AppKit/AppKit.h>
#include "gd_probe_target.h"

#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int gLogFd = -1;

static void write_log_line(NSString *line) {
    if (gLogFd < 0) return;
    const char *utf8 = line.UTF8String;
    if (!utf8) return;
    size_t len = strlen(utf8);
    const char *p = utf8;
    while (len > 0) {
        ssize_t n = write(gLogFd, p, len);
        if (n <= 0) break;
        p += n;
        len -= (size_t)n;
    }
}

static void log_event(NSEvent *ev) {
    NSEventType t = ev.type;
    if (t != NSEventTypeLeftMouseDown && t != NSEventTypeLeftMouseUp &&
        t != NSEventTypeRightMouseDown && t != NSEventTypeRightMouseUp &&
        t != NSEventTypeOtherMouseDown && t != NSEventTypeOtherMouseUp &&
        t != NSEventTypeMouseMoved && t != NSEventTypeLeftMouseDragged &&
        t != NSEventTypeRightMouseDragged && t != NSEventTypeOtherMouseDragged &&
        t != NSEventTypeKeyDown && t != NSEventTypeKeyUp &&
        t != NSEventTypeFlagsChanged && t != NSEventTypeScrollWheel) {
        return;
    }
    NSPoint loc = ev.locationInWindow;
    NSString *line = [NSString stringWithFormat:
        @"{\"type\":\"event\",\"event_type\":%lu,\"keycode\":%u,\"x\":%.2f,\"y\":%.2f,"
         "\"delta_y\":%d,\"delta_x\":%d,\"window_id\":%ld}\n",
        (unsigned long)t, (unsigned)ev.keyCode, (double)loc.x, (double)loc.y,
        (int)ev.scrollingDeltaY, (int)ev.scrollingDeltaX, (long)ev.windowNumber];
    write_log_line(line);
}

int gd_probe_frontmost_pid(void) {
    @autoreleasepool {
        NSRunningApplication *app = NSWorkspace.sharedWorkspace.frontmostApplication;
        return app ? (int)app.processIdentifier : 0;
    }
}

int gd_probe_target_run(int seconds, const char *log_path, int activate) {
    @autoreleasepool {
        if (log_path && log_path[0]) {
            umask(0077);
            gLogFd = open(log_path, O_WRONLY | O_CREAT | O_APPEND | O_NOFOLLOW, 0600);
        }
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
        NSRect frame = NSMakeRect(200, 220, 420, 260);
        NSWindow *win = [[NSWindow alloc] initWithContentRect:frame
                     styleMask:(NSWindowStyleMaskTitled | NSWindowStyleMaskClosable)
                       backing:NSBackingStoreBuffered
                         defer:NO];
        [win setTitle:@"goldendive-input-probe-target"];
        [win setReleasedWhenClosed:NO];
        NSView *view = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 420, 260)];
        [win setContentView:view];
        [win makeFirstResponder:view];
        if (activate) {
            [app activateIgnoringOtherApps:YES];
            [win makeKeyAndOrderFront:nil];
        } else {
            [win orderFrontRegardless];
        }

        CGFloat screenH = NSScreen.mainScreen.frame.size.height;
        double topY = (double)(screenH - (frame.origin.y + frame.size.height));
        NSString *meta = [NSString stringWithFormat:
            @"{\"type\":\"window\",\"pid\":%d,\"window_id\":%ld,\"x\":%.1f,\"y\":%.1f,"
             "\"w\":%.1f,\"h\":%.1f,\"active\":%d}\n",
            (int)getpid(), (long)win.windowNumber, (double)frame.origin.x, topY,
            (double)frame.size.width, (double)frame.size.height, activate ? 1 : 0];
        write_log_line(meta);

        [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskAny
                                              handler:^NSEvent *(NSEvent *ev) {
            log_event(ev);
            return ev;
        }];

        if (seconds > 0) {
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW,
                                         (int64_t)seconds * NSEC_PER_SEC),
                           dispatch_get_main_queue(), ^{
                [app terminate:nil];
            });
        }
        [app run];
        if (gLogFd >= 0) close(gLogFd);
    }
    return 0;
}
