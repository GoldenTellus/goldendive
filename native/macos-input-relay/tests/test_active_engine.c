// SPDX-License-Identifier: MIT
// test_active_engine.c — Active engine with a mocked bridge sink: relay,
// sender/shape rejection, queue overflow reset, f42 tunnel, lease/watchdogs,
// physical takeover + force-lock, SafetyGate refusal, cursor convergence,
// same-window fallback, offline fail-open and exit reset.

#include "gd_active.h"
#include "gd_input_filter.h"
#include "gd_relay_queue.h"

#include <assert.h>
#include <stdio.h>
#include <string.h>

typedef struct {
    uint8_t modifiers;
    uint8_t keys[GD_RELAY_KEYS6];
} mock_kbd;

typedef struct {
    uint32_t buttons;
    int8_t dx, dy, wy, wx;
} mock_ptr;

typedef struct {
    int resets;
    int keyboards;
    int pointings;
    int warps;
    int fail_reset;
    int fail_keyboard;
    int fail_pointing;
    mock_kbd kbd[512];
    int kbd_n;
    mock_ptr ptr[512];
    int ptr_n;
    double warp_x, warp_y;
    double cursor_x, cursor_y;
    int cursor_known;
} mock_bridge;

static int mb_status(void *u, SDBridgeReply *out) {
    (void)u;
    if (out) {
        memset(out, 0, sizeof(*out));
        out->ok = 1;
        out->connected = 1;
        out->kbd_ready = 1;
        out->pointing_ready = 1;
    }
    return 0;
}
static int mb_reset(void *u) {
    mock_bridge *m = (mock_bridge *)u;
    if (m->fail_reset) return -1;
    m->resets++;
    return 0;
}
static int mb_keyboard(void *u, uint8_t mods, const uint8_t keys6[6]) {
    mock_bridge *m = (mock_bridge *)u;
    if (m->fail_keyboard) return -1;
    if (m->kbd_n < 512) {
        m->kbd[m->kbd_n].modifiers = mods;
        memcpy(m->kbd[m->kbd_n].keys, keys6, GD_RELAY_KEYS6);
        m->kbd_n++;
    }
    m->keyboards++;
    return 0;
}
static int mb_pointing(void *u, uint32_t buttons, int8_t dx, int8_t dy,
                       int8_t wy, int8_t wx) {
    mock_bridge *m = (mock_bridge *)u;
    if (m->fail_pointing) return -1;
    if (m->ptr_n < 512) {
        m->ptr[m->ptr_n].buttons = buttons;
        m->ptr[m->ptr_n].dx = dx;
        m->ptr[m->ptr_n].dy = dy;
        m->ptr[m->ptr_n].wy = wy;
        m->ptr[m->ptr_n].wx = wx;
        m->ptr_n++;
    }
    m->pointings++;
    m->cursor_x += (double)dx;
    m->cursor_y += (double)dy;
    return 0;
}
static int mb_warp(void *u, double x, double y) {
    mock_bridge *m = (mock_bridge *)u;
    m->warps++;
    m->warp_x = x;
    m->warp_y = y;
    m->cursor_x = x;
    m->cursor_y = y;
    m->cursor_known = 1;
    return 0;
}
static int mb_cursor_pos(void *u, double *x, double *y) {
    mock_bridge *m = (mock_bridge *)u;
    if (!m->cursor_known) return -1;
    if (x) *x = m->cursor_x;
    if (y) *y = m->cursor_y;
    return 0;
}

static void mock_bind(mock_bridge *m, gd_bridge_sink *s) {
    memset(s, 0, sizeof(*s));
    s->user = m;
    s->status = mb_status;
    s->reset_all = mb_reset;
    s->keyboard = mb_keyboard;
    s->pointing = mb_pointing;
    s->warp = mb_warp;
    s->cursor_pos = mb_cursor_pos;
}

static gd_safety_input g_sin;
static int g_sfail;
static int safety_q(void *user, gd_safety_input *out) {
    (void)user;
    if (g_sfail) return -1;
    *out = g_sin;
    return 0;
}

static gd_sender_identity whitelist_entry(void) {
    gd_sender_identity id;
    memset(&id, 0, sizeof(id));
    id.pid = 4242;
    id.start_sec = 1;
    id.start_usec = 2;
    snprintf(id.identifier, sizeof(id.identifier), "com.example.sender");
    id.identity_flags =
        GD_IDENTITY_FLAG_VALID_SIGNATURE | GD_SENDER_REQUIRE_VALID_SIGNATURE;
    return id;
}

static gd_sender_identity candidate(void) {
    gd_sender_identity id = whitelist_entry();
    id.identity_flags = GD_IDENTITY_FLAG_VALID_SIGNATURE;
    return id;
}

static void setup_engine(gd_active_engine *e, mock_bridge *mb,
                         gd_bridge_sink *sink, int converge_sync) {
    memset(mb, 0, sizeof(*mb));
    mb->cursor_known = 1;
    mock_bind(mb, sink);
    gd_active_config cfg;
    gd_active_config_init(&cfg);
    cfg.converge_sync = converge_sync;
    gd_active_engine_init(e, &cfg);
    assert(gd_active_add_sender(e, &(gd_sender_identity){
                                      .pid = 4242,
                                      .start_sec = 1,
                                      .start_usec = 2,
                                      .identifier = "com.example.sender",
                                      .identity_flags =
                                          GD_IDENTITY_FLAG_VALID_SIGNATURE |
                                          GD_SENDER_REQUIRE_VALID_SIGNATURE,
                                  }) == 0);
    memset(&g_sin, 0, sizeof(g_sin));
    g_sin.available = 1;
    g_sin.action_confirmed = 1;
    g_sfail = 0;
    gd_active_set_safety_query(e, safety_q, NULL);
    gd_dev_learn_set_vhid(&e->dev, 0x1001, 0x1002);
    gd_active_set_backend_ready(e, 1);
    gd_active_set_window_context(e, 7000, 900);
    gd_active_set_cursor(e, 0, 0, 1);
    gd_active_set_generation(e, 1);
}

static gd_active_event make_event(int32_t type, int32_t tap,
                                  const gd_sender_identity *id) {
    gd_active_event ev;
    memset(&ev, 0, sizeof(ev));
    ev.type = type;
    ev.tap_id = tap;
    ev.f45 = 1;
    ev.timestamp_usec = 1000000;
    ev.generation = 1;
    ev.keycode = 0x00;
    if (id) {
        ev.sender = *id;
        ev.sender_resolved = 1;
        ev.f41 = id->pid;
    }
    return ev;
}

static void test_keyboard_relay(void) {
    gd_active_engine e;
    mock_bridge mb;
    gd_bridge_sink sink;
    setup_engine(&e, &mb, &sink, 0);
    gd_sender_identity id = candidate();
    gd_active_event ev = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &id);
    gd_active_result r;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    assert(r.consumed == 1 && r.reason == GD_SHAPE_OK);
    assert(mb.keyboards == 1 && mb.kbd[0].modifiers == 0);
    assert(mb.kbd[0].keys[0] == 0x04);
    assert(e.kbd_held == 1);

    ev.keycode = 0x0B; // B -> usage 0x05
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    assert(mb.kbd[1].keys[0] == 0x04 && mb.kbd[1].keys[1] == 0x05);

    ev.type = GD_EVT_KEY_UP;
    ev.keycode = 0x00;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    assert(mb.kbd[2].keys[0] == 0 && mb.kbd[2].keys[1] == 0x05);
    ev.keycode = 0x0B;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    assert(!gd_keys6_has_any(e.kbd_keys6) && e.kbd_held == 0);
    assert(e.counters.relayed == 4 && e.counters.relay_reports == 4);
    puts("[PASS] keyboard relay + 6KRO state");
}

static void test_sender_shape_rejection(void) {
    gd_active_engine e;
    mock_bridge mb;
    gd_bridge_sink sink;
    setup_engine(&e, &mb, &sink, 0);
    gd_active_result r;

    gd_sender_identity bad = candidate();
    snprintf(bad.identifier, sizeof(bad.identifier), "com.evil");
    gd_active_event ev = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &bad);
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_PASS_NORMALIZE);
    assert(r.reason == GD_SHAPE_NON_WHITELISTED_SENDER && r.consumed == 0);
    assert(mb.keyboards == 0 && e.counters.sender_rejections == 1);

    // PID reuse / start-time mismatch.
    gd_sender_identity reuse = candidate();
    reuse.start_usec = 3;
    ev = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &reuse);
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_PASS_NORMALIZE);
    assert(r.reason == GD_SHAPE_PRE_SPOOFED_NO_SENDER ||
           r.reason == GD_SHAPE_NON_WHITELISTED_SENDER);

    // Pre-spoofed f41==0 f87==0 with f42 set.
    ev = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, NULL);
    ev.f42 = 0xABC;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_PASS_NORMALIZE);
    assert(r.reason == GD_SHAPE_PRE_SPOOFED_NO_SENDER && r.consumed == 0);

    // Directed f40 keyboard stays native passthrough.
    gd_sender_identity id = candidate();
    ev = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &id);
    ev.f40 = 7000;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_PASS_NORMALIZE);
    assert(r.reason == GD_SHAPE_DIRECTED_F40_KEYBOARD && r.consumed == 0);

    // IME bypass precedes whitelist and offline.
    ev = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &id);
    ev.is_ime_sender = 1;
    gd_active_set_backend_ready(&e, 0);
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_PASS_UNTOUCHED);
    assert(r.reason == GD_SHAPE_IME && r.consumed == 0);
    gd_active_set_backend_ready(&e, 1);

    // SystemDefined HID defer / Session normalize / Annotated untouched.
    ev = make_event(GD_EVT_SYSTEM_DEFINED, GD_TAP_HID, &id);
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_DEFER);
    ev.tap_id = GD_TAP_SESSION;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_PASS_NORMALIZE);
    assert(r.normalized == 1 && r.out_fields.f41 == 0 &&
           r.out_fields.f45 == 1);
    ev.tap_id = GD_TAP_ANNOTATED;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_PASS_UNTOUCHED);

    // Retired generation passes untouched.
    ev = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &id);
    ev.generation = 99;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_PASS_UNTOUCHED);
    assert(r.reason == GD_SHAPE_RETIRED_GENERATION && r.consumed == 0);
    assert(e.counters.tap_retired == 1 && mb.keyboards == 0);
    puts("[PASS] sender/shape/IME/SystemDefined/generation rejection");
}

static void test_queue_overflow_reset(void) {
    gd_active_engine e;
    mock_bridge mb;
    gd_bridge_sink sink;
    setup_engine(&e, &mb, &sink, 0);
    for (int i = 0; i < GD_RELAY_QUEUE_CAP; i++) {
        gd_relay_item it;
        memset(&it, 0, sizeof(it));
        it.kind = GD_RELAY_KEY_DOWN;
        it.keycode = 0x00;
        assert(gd_relay_enqueue(&e.queue, &it) == 0);
    }
    assert(gd_relay_count(&e.queue) == GD_RELAY_QUEUE_CAP);
    uint64_t epoch = gd_relay_epoch(&e.queue);
    gd_sender_identity id = candidate();
    gd_active_event ev = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &id);
    gd_active_result r;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    assert(gd_relay_epoch(&e.queue) == epoch + 1);
    assert(e.queue.overflow_resets == 1);
    assert(e.counters.resets_overflow == 1);
    assert(mb.resets == 1 && mb.keyboards == 1);
    assert(mb.kbd[0].keys[0] == 0x04);
    puts("[PASS] queue overflow inserts RESET_ALL barrier + epoch");
}

static void test_f42_tunnel(void) {
    gd_active_engine e;
    mock_bridge mb;
    gd_bridge_sink sink;
    setup_engine(&e, &mb, &sink, 0);
    gd_sender_identity id = candidate();
    gd_active_event ev = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &id);
    gd_active_result r;
    uint64_t t0 = 1000000;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    int64_t token = gd_f42_carry(&e.f42);
    assert(token != 0 && gd_f42_active(&e.f42, t0));

    // VHID-origin mouse event at HID head is stamped with the tunnel token.
    uint64_t t1 = t0 + 100000;
    ev = make_event(GD_EVT_MOUSE_MOVED, GD_TAP_HID, NULL);
    ev.f87 = 0x1002;
    ev.timestamp_usec = t1;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_TUNNEL_KEEP);
    assert(r.normalized == 1 && r.out_fields.f42 == token);
    assert(e.counters.f42_stamps == 1);
    ev.f42 = r.out_fields.f42; // runtime writes normalized fields back

    // Session keeps; Annotated exit strips.
    ev.tap_id = GD_TAP_SESSION;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_TUNNEL_KEEP);
    assert(r.out_fields.f42 == token);
    ev.tap_id = GD_TAP_ANNOTATED;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_TUNNEL_STRIP);
    assert(r.normalized == 1 && r.out_fields.f42 == 0);
    assert(r.out_fields.f87 == 0x1002); // preserve VHID device id
    assert(e.counters.f42_strips == 1);

    // Session tail strips for move split.
    ev.tap_id = GD_TAP_SESSION_TAIL;
    ev.f42 = token;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_TUNNEL_STRIP);
    assert(r.out_fields.f42 == 0 && e.counters.f42_strips == 2);

    // f101 lock bit cleared when stamping/stripping.
    ev = make_event(GD_EVT_MOUSE_MOVED, GD_TAP_ANNOTATED, NULL);
    ev.f87 = 0x1002;
    ev.f42 = token;
    ev.f101 = 0x102;
    ev.timestamp_usec = t1;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_TUNNEL_STRIP);
    assert((r.out_fields.f101 & 0x02) == 0 && r.out_fields.f42 == 0);

    // Expiry clears the tunnel (last refresh was at t1, TTL 1.5s).
    gd_active_tick(&e, &sink, t0 + 2000000ULL);
    assert(gd_f42_carry(&e.f42) == 0);
    puts("[PASS] f42 stamp/keep/strip/expiry + f101 lock clear");
}

static void test_lease_watchdog(void) {
    gd_active_engine e;
    mock_bridge mb;
    gd_bridge_sink sink;
    setup_engine(&e, &mb, &sink, 0);
    gd_sender_identity id = candidate();
    uint64_t t0 = 1000000;
    gd_active_result r;

    // Explicit 4000ms lease covers mouse beyond 1.5s default watchdog.
    gd_active_event ev = make_event(GD_EVT_LEFT_DOWN, GD_TAP_ANNOTATED, &id);
    ev.timestamp_usec = t0;
    ev.hold_ms = 4000;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    assert(e.mouse_buttons == GD_HID_BTN_LEFT && mb.pointings == 1);
    int p0 = mb.pointings;
    gd_active_tick(&e, &sink, t0 + 1999999);
    assert(e.mouse_buttons == GD_HID_BTN_LEFT && mb.pointings == p0);
    gd_active_tick(&e, &sink, t0 + 3999999);
    assert(e.mouse_buttons == GD_HID_BTN_LEFT);
    gd_active_tick(&e, &sink, t0 + 4000000);
    assert(e.mouse_buttons == 0);
    assert(mb.pointings == p0 + 1 && mb.ptr[mb.ptr_n - 1].buttons == 0);
    assert(e.counters.watchdog_mouse_releases == 1);

    // Lease renewal is capped at start + 5000ms.
    setup_engine(&e, &mb, &sink, 0);
    ev = make_event(GD_EVT_LEFT_DOWN, GD_TAP_ANNOTATED, &id);
    ev.timestamp_usec = t0;
    ev.hold_ms = 2000;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    ev.timestamp_usec = t0 + 1500000;
    ev.hold_ms = 5000;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    assert(gd_lease_expire(&e.watchdog) == t0 + 5000000);
    gd_active_tick(&e, &sink, t0 + 4999999);
    assert(e.mouse_buttons == GD_HID_BTN_LEFT);
    gd_active_tick(&e, &sink, t0 + 5000000);
    assert(e.mouse_buttons == 0);

    // Default mouse watchdog 1.5s with no lease.
    setup_engine(&e, &mb, &sink, 0);
    ev = make_event(GD_EVT_LEFT_DOWN, GD_TAP_ANNOTATED, &id);
    ev.timestamp_usec = t0;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    gd_active_tick(&e, &sink, t0 + GD_MOUSE_WATCHDOG_USEC - 1);
    assert(e.mouse_buttons == GD_HID_BTN_LEFT);
    gd_active_tick(&e, &sink, t0 + GD_MOUSE_WATCHDOG_USEC);
    assert(e.mouse_buttons == 0);

    // Default keyboard watchdog 3s releases held keys.
    setup_engine(&e, &mb, &sink, 0);
    gd_active_event kd = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &id);
    kd.timestamp_usec = t0;
    assert(gd_active_process(&e, &kd, &sink, &r) == GD_DECIDE_RELAY);
    assert(e.kbd_held == 1);
    gd_active_tick(&e, &sink, t0 + GD_KEYBOARD_WATCHDOG_USEC - 1);
    assert(e.kbd_held == 1);
    gd_active_tick(&e, &sink, t0 + GD_KEYBOARD_WATCHDOG_USEC);
    assert(e.kbd_held == 0);
    assert(e.counters.watchdog_kbd_releases == 1);
    assert(mb.kbd[mb.kbd_n - 1].keys[0] == 0);
    puts("[PASS] hold_ms lease/watchdog (1.5s mouse / 3s keyboard / 5s cap)");
}

static void test_takeover_force_lock(void) {
    gd_active_engine e;
    mock_bridge mb;
    gd_bridge_sink sink;
    setup_engine(&e, &mb, &sink, 0);
    gd_sender_identity id = candidate();
    gd_active_result r;

    // Learn physical mouse device ID from a physical move.
    gd_active_event pm = make_event(GD_EVT_MOUSE_MOVED, GD_TAP_HID, NULL);
    pm.f87 = 0x9002;
    pm.x = 5;
    pm.y = 5;
    assert(gd_active_process(&e, &pm, &sink, &r) == GD_DECIDE_PASS_UNTOUCHED);
    assert(r.reason == GD_SHAPE_PHYSICAL_DEVICE);
    assert(gd_dev_learn_mouse_known(&e.dev));

    // Relay a synthetic mouse down so VHID state is held.
    gd_active_event down = make_event(GD_EVT_LEFT_DOWN, GD_TAP_ANNOTATED, &id);
    assert(gd_active_process(&e, &down, &sink, &r) == GD_DECIDE_RELAY);
    assert(e.mouse_buttons == GD_HID_BTN_LEFT);

    // Physical mouse button triggers takeover => ResetAll + force lock.
    gd_active_event phy = make_event(GD_EVT_LEFT_DOWN, GD_TAP_HID, NULL);
    phy.f87 = 0x9002;
    assert(gd_active_process(&e, &phy, &sink, &r) ==
           GD_DECIDE_PHYSICAL_TAKEOVER);
    assert(r.reason == GD_SHAPE_PHYSICAL_TAKEOVER && r.consumed == 0);
    assert(mb.resets >= 1 && e.counters.resets_takeover == 1);
    assert(e.force_lock.state == GD_FORCE_LOCKED);

    // While locked, synthetic relay passes through (never swallowed).
    gd_active_event kd = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &id);
    int kb = mb.keyboards;
    assert(gd_active_process(&e, &kd, &sink, &r) == GD_DECIDE_PASS_UNTOUCHED);
    assert(r.reason == GD_SHAPE_FORCE_LOCKED && r.consumed == 0 &&
           r.force_locked == 1);
    assert(e.counters.force_lock_denials == 1 && mb.keyboards == kb);

    // Explicit release emits a reset and re-enables relay.
    gd_active_force_release(&e, &sink, 1100000);
    assert(e.force_lock.state == GD_FORCE_UNLOCKED);
    assert(gd_active_process(&e, &kd, &sink, &r) == GD_DECIDE_RELAY);
    assert(mb.keyboards == kb + 1);

    // Physical Esc takeover while keyboard held.
    setup_engine(&e, &mb, &sink, 0);
    gd_active_event pk = make_event(GD_EVT_KEY_DOWN, GD_TAP_HID, NULL);
    pk.f87 = 0x9001;
    pk.keycode = 0x00;
    assert(gd_active_process(&e, &pk, &sink, &r) == GD_DECIDE_PASS_UNTOUCHED);
    gd_active_event skd = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &id);
    assert(gd_active_process(&e, &skd, &sink, &r) == GD_DECIDE_RELAY);
    gd_active_event esc = make_event(GD_EVT_KEY_DOWN, GD_TAP_HID, NULL);
    esc.f87 = 0x9001;
    esc.keycode = 53;
    assert(gd_active_process(&e, &esc, &sink, &r) ==
           GD_DECIDE_PHYSICAL_TAKEOVER);
    assert(e.force_lock.state == GD_FORCE_LOCKED);
    puts("[PASS] physical takeover + force-lock reset/passthrough/release");
}

static void test_safety_denial(void) {
    gd_active_engine e;
    mock_bridge mb;
    gd_bridge_sink sink;
    setup_engine(&e, &mb, &sink, 0);
    gd_sender_identity id = candidate();
    gd_active_event ev = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &id);
    gd_active_result r;

    g_sin.focused_is_password = 1;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_SAFETY_DENY);
    assert(r.reason == GD_SHAPE_SAFETY_PASSWORD && r.consumed == 1);
    assert(mb.keyboards == 0 && e.counters.safety_denials == 1);

    g_sin.focused_is_password = 0;
    g_sin.screen_locked = 1;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_SAFETY_DENY);
    assert(r.reason == GD_SHAPE_SAFETY_SCREEN_LOCKED);
    g_sin.screen_locked = 0;

    e.safety.require_confirmation = 1;
    g_sin.action_confirmed = 0;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_SAFETY_DENY);
    assert(r.reason == GD_SHAPE_SAFETY_UNCONFIRMED);
    e.safety.require_confirmation = 0;
    g_sin.action_confirmed = 1;

    // Gate unavailable fails closed.
    g_sfail = 1;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_SAFETY_DENY);
    assert(r.reason == GD_SHAPE_SAFETY_UNAVAILABLE);
    g_sfail = 0;
    g_sin.available = 1;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    puts("[PASS] SafetyGate password/lock/confirm/unavailable fail-closed");
}

static void test_cursor_and_warp(void) {
    gd_active_engine e;
    mock_bridge mb;
    gd_bridge_sink sink;
    setup_engine(&e, &mb, &sink, 1);
    gd_sender_identity id = candidate();
    gd_active_event ev = make_event(GD_EVT_MOUSE_MOVED, GD_TAP_ANNOTATED, &id);
    ev.x = 100;
    ev.y = 0;
    gd_active_result r;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    assert(mb.pointings == 4 && mb.cursor_x == 100);
    assert(mb.ptr[0].dx == 28 && mb.ptr[1].dx == 28 &&
           mb.ptr[2].dx == 28 && mb.ptr[3].dx == 16);
    assert(e.counters.cursor_steps == 4);

    // 5px micro-step landing.
    ev.x = 105;
    int before = mb.pointings;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    assert(mb.pointings - before == 4);
    assert(mb.ptr[before].dx == 2 && mb.ptr[before + 1].dx == 1 &&
           mb.ptr[before + 3].dx == 1);
    assert(mb.cursor_x == 105);

    // Far target warp fallback.
    ev.x = 10000;
    ev.y = 0;
    before = mb.pointings;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    assert(mb.warps == 1 && mb.warp_x == 10000 && mb.pointings == before);
    assert(e.counters.warp_fallbacks == 1 && mb.cursor_x == 10000);

    // Async cursor pacing: one step per 8ms tick.
    setup_engine(&e, &mb, &sink, 0);
    ev = make_event(GD_EVT_MOUSE_MOVED, GD_TAP_ANNOTATED, &id);
    ev.x = 100;
    ev.y = 0;
    ev.timestamp_usec = 1000000;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    assert(mb.pointings == 1 && mb.ptr[0].dx == 28 && e.cursor_pending == 1);
    gd_active_tick(&e, &sink, 1000000 + 1000);
    assert(mb.pointings == 1 || mb.pointings == 2); // WAIT unless pacing elapsed
    gd_active_tick(&e, &sink, 1000000 + 8000);
    assert(mb.pointings == 2 && mb.ptr[1].dx == 28);
    puts("[PASS] cursor convergence 28->2->1px, 8ms budget, warp fallback");
}

static void test_same_window(void) {
    gd_active_engine e;
    mock_bridge mb;
    gd_bridge_sink sink;
    setup_engine(&e, &mb, &sink, 0);
    gd_sender_identity id = candidate();
    gd_active_event ev = make_event(GD_EVT_MOUSE_MOVED, GD_TAP_ANNOTATED, &id);
    ev.x = 0;
    ev.y = 0;
    ev.f40 = 7000;
    ev.f91 = 900;
    gd_active_result r;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    assert(r.consumed == 1);

    ev.f91 = 0;
    ev.f92 = 0;
    ev.f51 = 0;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_PASS_NORMALIZE);
    assert(r.reason == GD_SHAPE_SAME_WINDOW_UNCONFIRMED);
    assert(r.consumed == 0);

    ev.f40 = 8000;
    ev.f91 = 900;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_PASS_NORMALIZE);
    assert(r.reason == GD_SHAPE_DIRECTED_F40_BACKGROUND_MOUSE);

    ev.f40 = 7000;
    ev.f91 = 901;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_PASS_NORMALIZE);
    assert(r.reason == GD_SHAPE_SAME_WINDOW_UNCONFIRMED);

    ev.f91 = 900;
    ev.f51 = 901;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_PASS_NORMALIZE);
    assert(r.reason == GD_SHAPE_DIRECTED_F51);
    puts("[PASS] PostToPid same-window fallback / background rejection");
}

static void test_offline_failure_exit(void) {
    gd_active_engine e;
    mock_bridge mb;
    gd_bridge_sink sink;
    setup_engine(&e, &mb, &sink, 0);
    gd_sender_identity id = candidate();
    gd_active_result r;
    gd_active_event down = make_event(GD_EVT_LEFT_DOWN, GD_TAP_ANNOTATED, &id);
    assert(gd_active_process(&e, &down, &sink, &r) == GD_DECIDE_RELAY);
    gd_active_set_backend_ready(&e, 0);
    gd_active_event kd = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &id);
    assert(gd_active_process(&e, &kd, &sink, &r) == GD_DECIDE_OFFLINE_FAILOPEN);
    assert(r.reason == GD_SHAPE_OFFLINE && r.consumed == 0);
    assert(mb.resets == 1 && e.counters.resets_offline == 1);
    assert(e.mouse_buttons == 0 && e.counters.relay_kbd == 0);

    // Bridge failure mid-relay fails open with deferred recovery reset.
    setup_engine(&e, &mb, &sink, 0);
    mb.fail_keyboard = 1;
    kd = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &id);
    assert(gd_active_process(&e, &kd, &sink, &r) == GD_DECIDE_OFFLINE_FAILOPEN);
    assert(r.consumed == 0 && e.backend_ready == 0);
    assert(e.counters.bridge_failures == 1);
    assert(e.degraded.counts[GD_DEGRADED_BACKEND_OFFLINE] == 1);
    assert(e.watchdog.recovery_reset == 1);
    mb.fail_keyboard = 0;
    gd_active_set_backend_ready(&e, 1);
    gd_active_tick(&e, &sink, 2000000);
    assert(mb.resets == 1 && e.counters.resets_recovery == 1);
    assert(e.watchdog.recovery_reset == 0);

    // Exit reset clears held state and tunnel.
    setup_engine(&e, &mb, &sink, 0);
    kd = make_event(GD_EVT_KEY_DOWN, GD_TAP_ANNOTATED, &id);
    assert(gd_active_process(&e, &kd, &sink, &r) == GD_DECIDE_RELAY);
    assert(e.kbd_held == 1 && gd_f42_carry(&e.f42) != 0);
    gd_active_exit_reset(&e, &sink);
    assert(mb.resets == 1 && e.kbd_held == 0);
    assert(gd_f42_carry(&e.f42) == 0 && e.counters.resets_exit == 1);
    puts("[PASS] offline fail-open/reset + bridge failure recovery + exit reset");
}

static void test_scroll_budget(void) {
    gd_active_engine e;
    mock_bridge mb;
    gd_bridge_sink sink;
    setup_engine(&e, &mb, &sink, 0);
    gd_sender_identity id = candidate();
    gd_active_event ev = make_event(GD_EVT_SCROLL_WHEEL, GD_TAP_ANNOTATED, &id);
    ev.scroll_dy = 3;
    ev.scroll_dx = 0;
    ev.timestamp_usec = 1000000;
    gd_active_result r;
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    assert(mb.pointings == 1 && mb.ptr[0].wy == 3);
    ev.scroll_dy = 4;
    ev.timestamp_usec = 1005000; // within 14ms budget -> deferred
    assert(gd_active_process(&e, &ev, &sink, &r) == GD_DECIDE_RELAY);
    assert(mb.pointings == 1 && e.counters.scroll_deferred == 1);
    gd_active_tick(&e, &sink, 1000000 + GD_SCROLL_MIN_INTERVAL_USEC);
    assert(mb.pointings == 2 && mb.ptr[1].wy == 4);

    // Zero-delta helper scroll is a no-op passthrough, not relay.
    gd_active_event z = make_event(GD_EVT_SCROLL_WHEEL, GD_TAP_ANNOTATED, &id);
    z.scroll_dy = 0;
    z.scroll_dx = 0;
    assert(gd_active_process(&e, &z, &sink, &r) == GD_DECIDE_HELPER_NOOP);
    assert(r.consumed == 0 && e.counters.helper_noop == 1);
    puts("[PASS] 14ms scroll budget + zero-delta helper no-op");
}

int main(void) {
    test_keyboard_relay();
    test_sender_shape_rejection();
    test_queue_overflow_reset();
    test_f42_tunnel();
    test_lease_watchdog();
    test_takeover_force_lock();
    test_safety_denial();
    test_cursor_and_warp();
    test_same_window();
    test_offline_failure_exit();
    test_scroll_budget();
    puts("test_active_engine: PASS");
    return 0;
}
