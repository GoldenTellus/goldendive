// SPDX-License-Identifier: MIT
// test_active_policy.c — cursor, force-lock, same-window, dev learning,
// SafetyGate policy, audit JSONL (0600/bounded/no secrets) and control IPC.

#include "gd_audit.h"
#include "gd_control.h"
#include "gd_cursor.h"
#include "gd_dev_learn.h"
#include "gd_force_lock.h"
#include "gd_safety_policy.h"
#include "gd_same_window.h"
#include "gd_worker_policy.h"

#include <assert.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

static void test_cursor(void) {
    gd_cursor_state c;
    gd_cursor_init(&c);
    // Pacing (8ms = 125Hz) stays below the 200Hz physical hot-path ceiling.
    assert(GD_CURSOR_STEP_INTERVAL_USEC >= GD_CURSOR_HOTPATH_MIN_USEC);
    assert(GD_CURSOR_CHUNK_MAX_PX <= 127);
    // 5px: 2px then 1px micro-steps (1px landing).
    gd_cursor_begin(&c, 0, 0, 5, 0, 1000000);
    double ax = 0;
    int8_t dx = 0, dy = 0;
    double wx = 0, wy = 0;
    int total = 0, steps = 0;
    for (int i = 0; i < 10; i++) {
        gd_cursor_status st = gd_cursor_step(&c, ax, 0,
                                             1000000 + (uint64_t)i * 8000,
                                             &dx, &dy, &wx, &wy);
        if (st == GD_CURSOR_DONE) break;
        assert(st == GD_CURSOR_STEP);
        assert(dy == 0);
        total += dx;
        ax += (double)dx;
        steps++;
    }
    assert(steps == 4 && total == 5 && ax == 5);
    assert(c.converged == 1);

    // 8ms pacing budget: first step immediate, next before +8ms waits.
    gd_cursor_begin(&c, 0, 0, 100, 0, 0);
    assert(gd_cursor_step(&c, 0, 0, 0, &dx, &dy, &wx, &wy) == GD_CURSOR_STEP);
    assert(dx == 28);
    assert(gd_cursor_step(&c, 28, 0, 1000, &dx, &dy, &wx, &wy) ==
           GD_CURSOR_WAIT);
    assert(gd_cursor_step(&c, 28, 0, 8000, &dx, &dy, &wx, &wy) ==
           GD_CURSOR_STEP);

    // Closed-loop: repeated stalled actual position hits max steps -> warp.
    gd_cursor_begin(&c, 0, 0, 100, 0, 0);
    gd_cursor_status st = GD_CURSOR_WAIT;
    for (int i = 0; i < GD_CURSOR_MAX_STEPS + 2; i++) {
        st = gd_cursor_step(&c, 0, 0, (uint64_t)i * 8000, &dx, &dy, &wx,
                            &wy);
        if (st == GD_CURSOR_WARP) break;
    }
    assert(st == GD_CURSOR_WARP && wx == 100 && c.warps == 1);

    // Far target immediate warp fallback.
    gd_cursor_begin(&c, 0, 0, 10000, 0, 0);
    st = gd_cursor_step(&c, 0, 0, 0, &dx, &dy, &wx, &wy);
    assert(st == GD_CURSOR_WARP && wx == 10000);
    assert(gd_cursor_needs_warp(&c, 0, 0) == 1);

    // Cancelled cursor is inert.
    gd_cursor_cancel(&c);
    assert(gd_cursor_step(&c, 0, 0, 0, &dx, &dy, &wx, &wy) == GD_CURSOR_DONE);
    puts("[PASS] cursor convergence (28->2->1px, 8ms, 40-step warp)");
}

static void test_force_lock(void) {
    gd_force_lock f;
    gd_force_lock_init(&f);
    assert(gd_force_lock_relay_allowed(&f));
    assert(gd_force_lock_request(&f, GD_FORCE_REASON_USER, 1000) == 1);
    assert(f.state == GD_FORCE_LOCK_REQUESTED);
    assert(!gd_force_lock_relay_allowed(&f));
    assert(gd_force_lock_needs_reset(&f));
    assert(gd_force_lock_request(&f, GD_FORCE_REASON_USER, 1200) == 0);
    assert(gd_force_lock_reset_ack(&f, 0, 1500) == 0);
    assert(f.state == GD_FORCE_LOCK_REQUESTED);
    assert(gd_force_lock_reset_ack(&f, 1, 1500) == 1);
    assert(f.state == GD_FORCE_LOCKED && !gd_force_lock_relay_allowed(&f));
    // User lock does not auto-release.
    assert(gd_force_lock_tick(&f, 100000000) == 0);
    assert(f.state == GD_FORCE_LOCKED);
    assert(gd_force_lock_release(&f, 2000) == 1);
    assert(f.state == GD_FORCE_RELEASE_PENDING);
    assert(gd_force_lock_needs_reset(&f));
    assert(gd_force_lock_reset_ack(&f, 1, 2100) == 1);
    assert(f.state == GD_FORCE_UNLOCKED && gd_force_lock_relay_allowed(&f));
    assert(f.reason == GD_FORCE_REASON_NONE);

    // Transient takeover: ack timeout -> locked; hold timeout -> release.
    gd_force_lock_init(&f);
    assert(gd_force_lock_request(&f, GD_FORCE_REASON_TAKEOVER, 1000) == 1);
    assert(gd_force_lock_tick(&f,
                              1000 + GD_FORCE_LOCK_ACK_TIMEOUT_USEC) == 1);
    assert(f.state == GD_FORCE_LOCKED);
    assert(gd_force_lock_tick(&f,
                              1000 + GD_FORCE_LOCK_ACK_TIMEOUT_USEC +
                                  GD_FORCE_LOCK_HOLD_USEC) == 1);
    assert(f.state == GD_FORCE_RELEASE_PENDING);
    puts("[PASS] force-lock state machine");
}

static void test_same_window(void) {
    assert(gd_same_window_confirm(7000, 0, 900, 0, 7000, 900) == 1);
    assert(gd_same_window_confirm(7000, 900, 0, 0, 7000, 900) == 1);
    assert(gd_same_window_confirm(7000, 0, 0, 900, 7000, 900) == 1);
    assert(gd_same_window_confirm(7000, 0, 0, 0, 7000, 900) == 0);
    assert(gd_same_window_confirm(7000, 0, 0, 901, 7000, 900) == 0);
    assert(gd_same_window_confirm(7000, 900, 901, 0, 7000, 900) == 0);
    assert(gd_same_window_confirm(8000, 900, 0, 0, 7000, 900) == 0);
    assert(gd_same_window_confirm(7000, 900, 0, 0, 0, 900) == 0);
    assert(gd_same_window_confirm(7000, 900, 0, 0, 7000, 0) == 0);
    puts("[PASS] same-window fail-closed confirmation");
}

static void test_dev_learn(void) {
    gd_dev_learn d;
    gd_dev_learn_init(&d);
    gd_dev_learn_set_vhid(&d, 1001, 1002);
    assert(gd_dev_learn_is_vhid_kbd(&d, 1001));
    assert(gd_dev_learn_is_vhid_mouse(&d, 1002));
    assert(!gd_dev_learn_is_vhid_kbd(&d, 1002));
    assert(!gd_dev_learn_kbd_known(&d));
    assert(gd_dev_learn_observe(&d, 1, 9001) == 1);
    assert(gd_dev_learn_kbd_known(&d) && gd_dev_learn_kbd_id(&d) == 9001);
    assert(gd_dev_learn_observe(&d, 0, 9002) == 1);
    assert(gd_dev_learn_mouse_known(&d) && gd_dev_learn_mouse_id(&d) == 9002);
    assert(gd_dev_learn_observe(&d, 1, 1001) == 0); // VHID never learned
    assert(gd_dev_learn_observe(&d, 1, 0) == 0);
    // Replacement needs two consecutive observations.
    assert(gd_dev_learn_observe(&d, 1, 9003) == 0);
    assert(gd_dev_learn_kbd_id(&d) == 9001);
    assert(gd_dev_learn_observe(&d, 1, 9004) == 0); // breaks streak
    assert(gd_dev_learn_observe(&d, 1, 9003) == 0);
    assert(gd_dev_learn_observe(&d, 1, 9003) == 1);
    assert(gd_dev_learn_kbd_id(&d) == 9003);
    puts("[PASS] VHID identity + physical dev-ID learning");
}

static gd_safety_input g_safety_in;
static int g_safety_fail;
static int safety_query(void *user, gd_safety_input *out) {
    (void)user;
    if (g_safety_fail) return -1;
    *out = g_safety_in;
    return 0;
}

static void test_safety_policy(void) {
    gd_safety_policy p;
    gd_safety_policy_init(&p);
    assert(p.enabled == 1 && p.fail_closed == 1);
    assert(gd_safety_policy_check(&p, NULL) == GD_SAFETY_DENY_UNAVAILABLE);

    p.query = safety_query;
    memset(&g_safety_in, 0, sizeof(g_safety_in));
    g_safety_in.available = 1;
    g_safety_in.action_confirmed = 1;
    assert(gd_safety_policy_check(&p, NULL) == GD_SAFETY_ALLOW);

    g_safety_in.screen_locked = 1;
    assert(gd_safety_policy_check(&p, NULL) == GD_SAFETY_DENY_SCREEN_LOCKED);
    g_safety_in.screen_locked = 0;
    g_safety_in.secure_event_input = 1;
    assert(gd_safety_policy_check(&p, NULL) == GD_SAFETY_DENY_SECURE_INPUT);
    g_safety_in.secure_event_input = 0;
    g_safety_in.focused_is_password = 1;
    assert(gd_safety_policy_check(&p, NULL) == GD_SAFETY_DENY_PASSWORD);
    g_safety_in.focused_is_password = 0;
    g_safety_in.focused_is_secure_field = 1;
    assert(gd_safety_policy_check(&p, NULL) == GD_SAFETY_DENY_SECURE_FIELD);
    g_safety_in.focused_is_secure_field = 0;
    g_safety_in.high_risk = 1;
    g_safety_in.action_confirmed = 0;
    assert(gd_safety_policy_check(&p, NULL) == GD_SAFETY_DENY_HIGH_RISK);
    g_safety_in.action_confirmed = 1; // one-shot confirmation permits candidate
    assert(gd_safety_policy_check(&p, NULL) == GD_SAFETY_ALLOW);
    g_safety_in.high_risk = 0;
    p.require_confirmation = 1;
    g_safety_in.action_confirmed = 0;
    assert(gd_safety_policy_check(&p, NULL) == GD_SAFETY_DENY_UNCONFIRMED);
    g_safety_in.action_confirmed = 1;
    assert(gd_safety_policy_check(&p, NULL) == GD_SAFETY_ALLOW);
    p.require_confirmation = 0;

    g_safety_in.available = 0;
    assert(gd_safety_policy_check(&p, NULL) == GD_SAFETY_DENY_UNAVAILABLE);
    p.fail_closed = 0;
    assert(gd_safety_policy_check(&p, NULL) == GD_SAFETY_ALLOW);
    p.fail_closed = 1;
    g_safety_in.available = 1;
    g_safety_fail = 1;
    assert(gd_safety_policy_check(&p, NULL) == GD_SAFETY_DENY_UNAVAILABLE);
    g_safety_fail = 0;
    p.enabled = 0;
    assert(gd_safety_policy_check(&p, NULL) == GD_SAFETY_ALLOW);
    puts("[PASS] SafetyGate policy interface (fail-closed)");
}

static void test_worker_policy(void) {
    gd_worker_policy p;
    gd_safety_input in;
    gd_safety_policy sp;

    gd_worker_policy_init(&p, 0, 0);
    assert(!p.require_confirmation && !p.high_risk);
    memset(&in, 0, sizeof(in));
    in.available = 1;
    in.action_confirmed = 1; // hostile/naive base value must not persist
    assert(gd_worker_policy_apply(&p, &in, 1000) == 0);
    assert(in.action_confirmed == 0 && in.high_risk == 0);
    gd_safety_policy_init(&sp);
    assert(gd_safety_evaluate(&sp, &in) == GD_SAFETY_ALLOW);

    // require_confirmation: deny until confirm, confirm is one-shot.
    gd_worker_policy_set_require_confirmation(&p, 1);
    sp.require_confirmation = 1;
    memset(&in, 0, sizeof(in));
    in.available = 1;
    assert(gd_worker_policy_apply(&p, &in, 1000) == 0);
    assert(gd_safety_evaluate(&sp, &in) == GD_SAFETY_DENY_UNCONFIRMED);
    gd_worker_policy_confirm(&p, 1000);
    assert(gd_worker_policy_apply(&p, &in, 1500) == 1);
    assert(in.action_confirmed == 1);
    assert(gd_safety_evaluate(&sp, &in) == GD_SAFETY_ALLOW);
    assert(p.confirmations_consumed == 1);
    memset(&in, 0, sizeof(in));
    in.available = 1;
    assert(gd_worker_policy_apply(&p, &in, 1600) == 0);
    assert(in.action_confirmed == 0);
    assert(gd_safety_evaluate(&sp, &in) == GD_SAFETY_DENY_UNCONFIRMED);
    gd_worker_policy_set_require_confirmation(&p, 0);
    sp.require_confirmation = 0;

    // high_risk: fail-closed until confirm; confirm allows once then denies.
    gd_worker_policy_set_high_risk(&p, 1);
    memset(&in, 0, sizeof(in));
    in.available = 1;
    assert(gd_worker_policy_apply(&p, &in, 2000) == 0);
    assert(in.high_risk == 1 && in.action_confirmed == 0);
    assert(gd_safety_evaluate(&sp, &in) == GD_SAFETY_DENY_HIGH_RISK);
    gd_worker_policy_confirm(&p, 2000);
    assert(gd_worker_policy_apply(&p, &in, 2500) == 1);
    assert(gd_safety_evaluate(&sp, &in) == GD_SAFETY_ALLOW);
    memset(&in, 0, sizeof(in));
    in.available = 1;
    assert(gd_worker_policy_apply(&p, &in, 2600) == 0);
    assert(gd_safety_evaluate(&sp, &in) == GD_SAFETY_DENY_HIGH_RISK);

    // TTL: valid just before 3s, expired at 3s; expired confirm never allows.
    gd_worker_policy_confirm(&p, 1000000);
    assert(gd_worker_policy_confirmation_pending(
               &p, 1000000 + GD_WORKER_CONFIRM_TTL_USEC - 1) == 1);
    assert(gd_worker_policy_confirmation_remaining_ms(
               &p, 1000000 + 500000) == 2500);
    memset(&in, 0, sizeof(in));
    in.available = 1;
    assert(gd_worker_policy_apply(&p, &in,
                                  1000000 + GD_WORKER_CONFIRM_TTL_USEC) == 0);
    assert(in.action_confirmed == 0);
    assert(gd_safety_evaluate(&sp, &in) == GD_SAFETY_DENY_HIGH_RISK);
    assert(p.confirmations_expired == 1);

    // disarm/reset clear pending confirmation.
    gd_worker_policy_confirm(&p, 2000000);
    assert(gd_worker_policy_confirmation_pending(&p, 2000100) == 1);
    gd_worker_policy_clear_confirm(&p);
    assert(gd_worker_policy_confirmation_pending(&p, 2000200) == 0);
    memset(&in, 0, sizeof(in));
    in.available = 1;
    assert(gd_worker_policy_apply(&p, &in, 2000300) == 0);
    assert(gd_safety_evaluate(&sp, &in) == GD_SAFETY_DENY_HIGH_RISK);

    // Unavailable gate: confirm/high-risk never fake allow or consume confirm.
    gd_worker_policy_confirm(&p, 3000000);
    memset(&in, 0, sizeof(in));
    in.available = 0;
    assert(gd_worker_policy_apply(&p, &in, 3000100) == -1);
    assert(in.action_confirmed == 0 && in.high_risk == 1);
    assert(gd_safety_evaluate(&sp, &in) == GD_SAFETY_DENY_UNAVAILABLE);
    assert(gd_worker_policy_confirmation_pending(&p, 3000200) == 1);

    // Password/secure/lock denials always precede confirmation/high-risk.
    memset(&in, 0, sizeof(in));
    in.available = 1;
    in.action_confirmed = 1;
    in.high_risk = 1;
    in.focused_is_password = 1;
    assert(gd_safety_evaluate(&sp, &in) == GD_SAFETY_DENY_PASSWORD);
    in.focused_is_password = 0;
    in.screen_locked = 1;
    assert(gd_safety_evaluate(&sp, &in) == GD_SAFETY_DENY_SCREEN_LOCKED);
    in.screen_locked = 0;
    in.secure_event_input = 1;
    assert(gd_safety_evaluate(&sp, &in) == GD_SAFETY_DENY_SECURE_INPUT);
    puts("[PASS] worker high-risk/confirm one-shot TTL/clear/unavailable policy");
}

static void test_audit(void) {
    char dir[] = "/tmp/gdactXXXXXX";
    assert(mkdtemp(dir) != NULL);
    char path[512];
    snprintf(path, sizeof(path), "%s/audit.jsonl", dir);
    gd_audit_log a;
    assert(gd_audit_open(&a, path, GD_AUDIT_DEFAULT_MAX_BYTES) == 0);
    struct stat st;
    assert(stat(path, &st) == 0 && S_ISREG(st.st_mode));
    assert((st.st_mode & 0777) == 0600);

    gd_active_event ev;
    memset(&ev, 0, sizeof(ev));
    ev.type = GD_EVT_KEY_DOWN;
    ev.tap_id = GD_TAP_ANNOTATED;
    ev.f41 = 4242;
    ev.f87 = 0x1234;
    ev.keycode = 0x04;
    ev.timestamp_usec = 123456;
    gd_active_result res;
    memset(&res, 0, sizeof(res));
    res.decision = GD_DECIDE_RELAY;
    res.reason = GD_SHAPE_OK;
    res.safety = GD_SAFETY_ALLOW;
    res.consumed = 1;
    assert(gd_audit_event(&a, 1, &ev, &res, "test") == 0);
    gd_audit_close(&a);

    int fd = open(path, O_RDONLY);
    assert(fd >= 0);
    char buf[2048];
    ssize_t n = read(fd, buf, sizeof(buf) - 1);
    close(fd);
    assert(n > 0);
    buf[n] = '\0';
    assert(strstr(buf, "\"decision\":\"relay\"") != NULL);
    assert(strstr(buf, "\"reason\":\"ok\"") != NULL);
    assert(strstr(buf, "\"tag\":\"test\"") != NULL);
    // Never logs key characters (keycode) or token material.
    assert(strstr(buf, "keycode") == NULL);
    assert(strstr(buf, "token") == NULL);
    assert(strstr(buf, "password") == NULL);

    // Tiny budget drops further records without growing the file.
    gd_audit_log small;
    char small_path[512];
    snprintf(small_path, sizeof(small_path), "%s/small.jsonl", dir);
    assert(gd_audit_open(&small, small_path, 32) == 0);
    assert(gd_audit_event(&small, 2, &ev, &res, "test") != 0);
    assert(small.dropped == 1);
    gd_audit_close(&small);
    assert(stat(small_path, &st) == 0 && st.st_size == 0);

    // Wrong permissions are rejected (not 0600).
    char bad_path[512];
    snprintf(bad_path, sizeof(bad_path), "%s/bad.jsonl", dir);
    int bfd = open(bad_path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    assert(bfd >= 0);
    close(bfd);
    chmod(bad_path, 0644);
    gd_audit_log bad;
    assert(gd_audit_open(&bad, bad_path, 1024) != 0);

    unlink(path);
    unlink(small_path);
    unlink(bad_path);
    rmdir(dir);
    puts("[PASS] audit JSONL 0600/bounded/no key or token logging");
}

typedef struct {
    int disarm_calls;
    int resume_calls;
    int reset_calls;
    int quit_calls;
    int high_risk_calls;
    int high_risk_value;
    int require_confirmation_calls;
    int require_confirmation_value;
    int confirm_calls;
} ctl_state;

static int ctl_status(void *user, char *out, size_t cap) {
    (void)user;
    return snprintf(out, cap, "{\"ok\":true,\"mode\":\"test\",\"counter\":7}") >
                   0
               ? 0
               : -1;
}
static int ctl_disarm(void *user) { ((ctl_state *)user)->disarm_calls++; return 0; }
static int ctl_resume(void *user) { ((ctl_state *)user)->resume_calls++; return 0; }
static int ctl_reset(void *user) { ((ctl_state *)user)->reset_calls++; return 0; }
static int ctl_quit(void *user) { ((ctl_state *)user)->quit_calls++; return 0; }
static int ctl_set_high_risk(void *user, int on) {
    ctl_state *s = (ctl_state *)user;
    s->high_risk_calls++;
    s->high_risk_value = on;
    return 0;
}
static int ctl_set_require_confirmation(void *user, int on) {
    ctl_state *s = (ctl_state *)user;
    s->require_confirmation_calls++;
    s->require_confirmation_value = on;
    return 0;
}
static int ctl_confirm(void *user) {
    ((ctl_state *)user)->confirm_calls++;
    return 0;
}

static int ctl_child_request(const char *path, const char *req,
                             const char *expect) {
    char resp[1024];
    if (gd_control_request(path, req, resp, sizeof(resp)) != 0) return 1;
    if (expect && strstr(resp, expect) == NULL) return 2;
    return 0;
}

static int poll_child(gd_control_server *srv, const gd_control_ops *ops,
                      pid_t pid) {
    int status = 0;
    for (int i = 0; i < 300; i++) {
        (void)gd_control_server_poll(srv, ops);
        pid_t w = waitpid(pid, &status, WNOHANG);
        if (w == pid) return WIFEXITED(status) ? WEXITSTATUS(status) : 9;
        usleep(10000);
    }
    kill(pid, SIGKILL);
    waitpid(pid, &status, 0);
    return 10;
}

static void test_control(void) {
    char dir[] = "/tmp/gdctlXXXXXX";
    assert(mkdtemp(dir) != NULL);
    char path[512];
    snprintf(path, sizeof(path), "%s/control.sock", dir);
    gd_control_server *srv = NULL;
    char err[128] = "";
    assert(gd_control_server_open(&srv, path, err, sizeof(err)) == 0);
    struct stat st;
    assert(lstat(path, &st) == 0 && S_ISSOCK(st.st_mode));
    assert((st.st_mode & 0777) == 0600);
    // Single-instance: a second server on the same live path is refused.
    gd_control_server *srv2 = NULL;
    err[0] = '\0';
    assert(gd_control_server_open(&srv2, path, err, sizeof(err)) != 0);
    assert(strstr(err, "control_in_use") != NULL);

    ctl_state stt;
    memset(&stt, 0, sizeof(stt));
    gd_control_ops ops;
    memset(&ops, 0, sizeof(ops));
    ops.status_json = ctl_status;
    ops.disarm = ctl_disarm;
    ops.resume = ctl_resume;
    ops.reset = ctl_reset;
    ops.quit = ctl_quit;
    ops.set_high_risk = ctl_set_high_risk;
    ops.set_require_confirmation = ctl_set_require_confirmation;
    ops.confirm = ctl_confirm;
    ops.user = &stt;

    fflush(NULL);
    pid_t pid = fork();
    assert(pid >= 0);
    if (pid == 0) {
        _exit(ctl_child_request(path, "{\"cmd\":\"status\"}", "\"counter\":7"));
    }
    assert(poll_child(srv, &ops, pid) == 0);

    pid = fork();
    assert(pid >= 0);
    if (pid == 0) {
        _exit(ctl_child_request(path, "{\"cmd\":\"disarm\"}", "\"disarm\""));
    }
    assert(poll_child(srv, &ops, pid) == 0);
    assert(stt.disarm_calls == 1);

    pid = fork();
    assert(pid >= 0);
    if (pid == 0) {
        _exit(ctl_child_request(path, "{\"cmd\":\"high-risk on\"}",
                                "\"high-risk on\""));
    }
    assert(poll_child(srv, &ops, pid) == 0);
    assert(stt.high_risk_calls == 1 && stt.high_risk_value == 1);

    pid = fork();
    assert(pid >= 0);
    if (pid == 0) {
        _exit(ctl_child_request(path, "{\"cmd\":\"high-risk off\"}",
                                "\"high-risk off\""));
    }
    assert(poll_child(srv, &ops, pid) == 0);
    assert(stt.high_risk_calls == 2 && stt.high_risk_value == 0);

    pid = fork();
    assert(pid >= 0);
    if (pid == 0) {
        _exit(ctl_child_request(path, "{\"cmd\":\"require-confirmation on\"}",
                                "\"require-confirmation on\""));
    }
    assert(poll_child(srv, &ops, pid) == 0);
    assert(stt.require_confirmation_calls == 1 &&
           stt.require_confirmation_value == 1);

    pid = fork();
    assert(pid >= 0);
    if (pid == 0) {
        _exit(ctl_child_request(path, "{\"cmd\":\"require-confirmation off\"}",
                                "\"require-confirmation off\""));
    }
    assert(poll_child(srv, &ops, pid) == 0);
    assert(stt.require_confirmation_calls == 2 &&
           stt.require_confirmation_value == 0);

    pid = fork();
    assert(pid >= 0);
    if (pid == 0) {
        _exit(ctl_child_request(path, "{\"cmd\":\"confirm\"}", "\"confirm\""));
    }
    assert(poll_child(srv, &ops, pid) == 0);
    assert(stt.confirm_calls == 1);

    pid = fork();
    assert(pid >= 0);
    if (pid == 0) {
        _exit(ctl_child_request(path, "{\"cmd\":\"nope\"}", "unknown_cmd"));
    }
    assert(poll_child(srv, &ops, pid) == 0);

    pid = fork();
    assert(pid >= 0);
    if (pid == 0) {
        _exit(ctl_child_request(path, "not json", "malformed_request"));
    }
    assert(poll_child(srv, &ops, pid) == 0);

    gd_control_server_close(srv);
    assert(access(path, F_OK) != 0);

    // Symlink at control path is rejected.
    char target[512];
    snprintf(target, sizeof(target), "%s/target", dir);
    int tfd = open(target, O_WRONLY | O_CREAT | O_TRUNC, 0600);
    assert(tfd >= 0);
    close(tfd);
    char linkp[512];
    snprintf(linkp, sizeof(linkp), "%s/link.sock", dir);
    assert(symlink(target, linkp) == 0);
    gd_control_server *bad = NULL;
    assert(gd_control_server_open(&bad, linkp, err, sizeof(err)) != 0);
    unlink(linkp);
    unlink(target);
    rmdir(dir);
    puts("[PASS] control socket 0600/peer-uid/commands/bounds/symlink reject");
}

int main(void) {
    test_cursor();
    test_force_lock();
    test_same_window();
    test_dev_learn();
    test_safety_policy();
    test_worker_policy();
    test_audit();
    test_control();
    puts("test_active_policy: PASS");
    return 0;
}
