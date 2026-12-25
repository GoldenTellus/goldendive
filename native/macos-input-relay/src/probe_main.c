// SPDX-License-Identifier: MIT
// probe_main.c — macos-input-probe CLI entry point.

#include "probe_common.h"
#include "gd_probe_target.h"

#include <stdio.h>
#include <string.h>

static void usage(void) {
    fputs(
        "macos-input-probe — goldendive T1–T8 input visibility probe\n"
        "\n"
        "Usage:\n"
        "  macos-input-probe status [--json] [--manifest PATH]\n"
        "  macos-input-probe classify [--json] --type TYPE --f41 PID ...\n"
        "  macos-input-probe taps [--json] [--duration-ms N] [--points hid,session,annotated]\n"
        "  macos-input-probe inject --path PATH [--json] [fields...]\n"
        "  macos-input-probe matrix [--json] [--execute] [--spawn-target] ...\n"
        "  macos-input-probe target [--seconds N] [--log PATH] [--activate]\n"
        "\n"
        "Privacy: only keycodes/use codes/coords/field numbers are logged; never text.\n",
        stdout);
}

int main(int argc, char **argv) {
    if (argc < 2) {
        usage();
        return 2;
    }
    const char *cmd = argv[1];
    if (strcmp(cmd, "--help") == 0 || strcmp(cmd, "-h") == 0 ||
        strcmp(cmd, "help") == 0) {
        usage();
        return 0;
    }
    if (strcmp(cmd, "status") == 0) return probe_cmd_status(argc, argv);
    if (strcmp(cmd, "classify") == 0) return probe_cmd_classify(argc, argv);
    if (strcmp(cmd, "taps") == 0) return probe_cmd_taps(argc, argv);
    if (strcmp(cmd, "inject") == 0) return probe_cmd_inject(argc, argv);
    if (strcmp(cmd, "matrix") == 0 || probe_flag(argc, argv, "--matrix")) {
        return probe_cmd_matrix(argc, argv);
    }
    if (strcmp(cmd, "target") == 0) {
        int seconds = (int)probe_arg_ll(argc, argv, "--seconds", 0);
        const char *log = probe_arg(argc, argv, "--log");
        int activate = probe_flag(argc, argv, "--activate") ? 1 : 0;
        return gd_probe_target_run(seconds, log, activate);
    }
    fprintf(stderr, "unknown command: %s\n", cmd);
    usage();
    return 2;
}
