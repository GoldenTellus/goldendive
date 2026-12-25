// SPDX-License-Identifier: MIT
// probe_status.c — `macos-input-probe status` (read-only environment report).

#include "probe_common.h"
#include "gd_compat.h"
#include "gd_event_tap.h"
#include "gd_skylight.h"

#include <sys/sysctl.h>
#include <string.h>
#include <unistd.h>

static void read_os_version(char *out, size_t cap, gd_macos_version *ver) {
    char buf[64] = {0};
    size_t len = sizeof(buf) - 1;
    if (sysctlbyname("kern.osproductversion", buf, &len, NULL, 0) != 0) {
        snprintf(buf, sizeof(buf), "unknown");
    }
    snprintf(out, cap, "%s", buf);
    memset(ver, 0, sizeof(*ver));
    gd_parse_version(buf, ver);
}

int probe_cmd_status(int argc, char **argv) {
    int as_json = probe_flag(argc, argv, "--json");
    probe_opts opts;
    probe_opts_from_args(argc, argv, &opts);
    probe_bridge_status bs;
    int bridge_rc = probe_bridge_status_query(&opts, &bs);
    gd_skylight_init(NULL);

    char osver[64];
    gd_macos_version ver;
    read_os_version(osver, sizeof(osver), &ver);
    int listen_ok = gd_listen_access_preflight();
    int post_ok = gd_post_access_preflight();
    unsigned sls_opts = gd_sls_window_capture_options(ver.major, ver.minor);
    int sysdef_excluded = gd_sysdef_excluded_from_annotated(ver.major);

    if (as_json) {
        fputs("{\"ok\":true", stdout);
        fputs(",\"macos\":", stdout); probe_json_string(stdout, osver);
        fprintf(stdout, ",\"macos_major\":%d,\"macos_minor\":%d", ver.major, ver.minor);
        fprintf(stdout, ",\"arch\":\"arm64\",\"pid\":%d", (int)getpid());
        fputs(",\"listen_access\":", stdout); probe_json_bool(stdout, listen_ok);
        fputs(",\"post_access\":", stdout); probe_json_bool(stdout, post_ok);
        fputs(",\"skylight\":", stdout); probe_json_string(stdout, gd_skylight_status_text());
        fprintf(stdout, ",\"sls_capture_opts\":%u,\"sysdef_excluded_from_annotated\":%d",
                sls_opts, sysdef_excluded);
        fputs(",\"bridge\":", stdout);
        probe_bridge_status_json(stdout, &bs);
        fputs("}\n", stdout);
    } else {
        printf("macOS: %s (%s)\n", osver, "arm64");
        printf("permissions: listen_access=%d post_access=%d\n", listen_ok, post_ok);
        printf("skylight: %s\n", gd_skylight_status_text());
        printf("compat: slsCaptureOpts=0x%x sysDefAnnotatedExcluded=%d\n",
               sls_opts, sysdef_excluded);
        printf("bridge: manifest_ok=%d open=%d ok=%d connected=%d kbd=%d pointing=%d driver=%d/%d\n",
               bs.manifest_ok, bs.bridge_open, bs.bridge_ok, bs.connected,
               bs.kbd_ready, bs.pointing_ready, bs.driver_activated,
               bs.driver_connected);
        printf("bridge pid=%d sent=%llu failed=%llu vhid_dev mouse=0x%llx kbd=0x%llx\n",
               bs.bridge_pid, (unsigned long long)bs.reports_sent,
               (unsigned long long)bs.reports_failed,
               (unsigned long long)bs.vhid_mouse_dev_id,
               (unsigned long long)bs.vhid_kbd_dev_id);
        printf("bridge endpoint=%s\n", bs.endpoint_file);
        if (bs.detail[0]) printf("bridge detail=%s\n", bs.detail);
    }
    return bridge_rc == 0 ? 0 : 2;
}
