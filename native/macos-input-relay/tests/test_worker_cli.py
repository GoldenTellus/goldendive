#!/usr/bin/env python3
"""Worker CLI + mock-bridge integration tests (no real taps/TCC/input)."""
import json
import os
import plistlib
import re
import secrets
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading

WORKER = sys.argv[1] if len(sys.argv) > 1 else ".build/macos-input-relay-worker"
MAGIC = 0x53445648
OP_STATUS, OP_POINTING, OP_KEYBOARD, OP_RESET, OP_AUTH = 1, 2, 3, 4, 5
REQ_LEN, REPLY_LEN = 76, 32
WL = "pid=4242,start_sec=1,start_usec=2,id=com.example.sender"
SENDER = ("sender_pid=4242,sender_start_sec=1,sender_start_usec=2,"
          "sender_id=com.example.sender")


def run(args, expect_rc=None):
    p = subprocess.run([WORKER] + args, capture_output=True, text=True,
                       timeout=30)
    if expect_rc is not None and p.returncode != expect_rc:
        raise AssertionError(f"{args} rc={p.returncode} (want {expect_rc})\n"
                             f"stdout={p.stdout}\nstderr={p.stderr}")
    return p


def jrun(args, expect_rc=0):
    p = run(args, expect_rc=expect_rc)
    try:
        return json.loads(p.stdout.strip()), p
    except json.JSONDecodeError as e:
        raise AssertionError(f"bad json for {args}: {e}\n{p.stdout}")


def no_token_leak(text):
    assert not re.search(r"[0-9a-fA-F]{64}", text), "64-hex token-like blob"


def test_status():
    d, p = jrun(["--status", "--json"])
    assert d["schema"] == "goldendive.input-relay.status.v1"
    assert d["mode"] == "status" and d["ok"] is True
    for k in ("listen", "post", "screen_recording", "ax_trusted"):
        assert k in d["preflight"]
    assert "ready" in d["bridge"] and "detail" in d["bridge"]
    assert d["engine"]["safety"]["enabled"] is True
    assert d["engine"]["force_lock"]["state"] == "unlocked"
    no_token_leak(p.stdout + p.stderr)
    print("[PASS] worker --status JSON")


def test_whitelist_self_flag():
    for flag in ("--whitelist-self", "--no-whitelist-self"):
        d, p = jrun(["--status", "--json", flag])
        assert d["ok"] is True and d["mode"] == "status"
        no_token_leak(p.stdout + p.stderr)
    ev = f"type=keydown,tap=3,f41=4242,keycode=0x00,{SENDER}"
    d, _ = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist-self",
                 "--whitelist", WL, "--simulate", ev])
    assert d["results"][0]["decision"] == "relay"
    print("[PASS] --whitelist-self/--no-whitelist-self flags")


def test_dry_run_keyboard():
    ev_dn = f"type=keydown,tap=3,f41=4242,keycode=0x00,{SENDER}"
    ev_up = f"type=keyup,tap=3,f41=4242,keycode=0x00,{SENDER}"
    d, p = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist", WL,
                 "--simulate", ev_dn, "--simulate", ev_up])
    assert d["ok"] is True and d["status"]["mode"] == "dry_run"
    assert [r["decision"] for r in d["results"]] == ["relay", "relay"]
    assert all(r["consumed"] for r in d["results"])
    assert d["reports"]["keyboards"] == 2
    assert d["reports"]["reports"][0]["keys"][0] == 4  # HID usage A
    assert d["reports"]["reports"][1]["keys"] == [0, 0, 0, 0, 0, 0]
    c = d["status"]["engine"]["counters"]
    assert c["events"] == 2 and c["relayed"] == 2 and c["relay_reports"] == 2
    no_token_leak(p.stdout + p.stderr)

    d, _ = jrun(["--run", "--once", "--mock-bridge", "--json", "--whitelist",
                 WL, "--simulate", ev_dn])
    assert d["status"]["mode"] == "mock"
    assert d["results"][0]["decision"] == "relay"
    print("[PASS] dry-run/mock keyboard relay + reports")


def test_sender_shape_rejection():
    # No sender identity -> non-whitelisted passthrough, no reports.
    d, _ = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist", WL,
                 "--simulate", "type=keydown,tap=3,f41=4242,keycode=0x00"])
    assert d["results"][0]["decision"] == "pass_normalize"
    assert d["results"][0]["reason"] == "non_whitelisted_sender"
    assert d["results"][0]["consumed"] is False
    assert d["reports"]["keyboards"] == 0

    # Wrong identifier -> rejected even with pid/start.
    ev = ("type=keydown,tap=3,f41=4242,keycode=0x00,sender_pid=4242,"
          "sender_start_sec=1,sender_start_usec=2,sender_id=com.evil")
    d, _ = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist", WL,
                 "--simulate", ev])
    assert d["results"][0]["reason"] == "non_whitelisted_sender"
    assert d["reports"]["keyboards"] == 0

    # Pre-spoofed f41==0 f87==0 with f42.
    d, _ = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist", WL,
                 "--simulate", "type=mousemove,tap=3,f42=0xabc"])
    assert d["results"][0]["decision"] == "pass_normalize"
    assert d["results"][0]["reason"] == "pre_spoofed_no_sender"
    assert d["reports"]["pointings"] == 0

    # Directed f40 keyboard passthrough.
    d, _ = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist", WL,
                 "--simulate", f"type=keydown,tap=3,f41=4242,f40=7000,{SENDER}"])
    assert d["results"][0]["reason"] == "directed_f40_keyboard"
    assert d["reports"]["keyboards"] == 0

    # Retired generation + SystemDefined policy.
    d, _ = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist", WL,
                 "--simulate", f"type=keydown,tap=3,f41=4242,gen=99,{SENDER}",
                 "--simulate", f"type=sysdef,tap=1,f41=4242,{SENDER}",
                 "--simulate", f"type=sysdef,tap=2,f41=4242,{SENDER}",
                 "--simulate", f"type=sysdef,tap=3,f41=4242,{SENDER}"])
    assert d["results"][0]["reason"] == "retired_generation"
    assert d["results"][0]["consumed"] is False
    assert d["results"][1]["decision"] == "defer"
    assert d["results"][2]["decision"] == "pass_normalize"
    assert d["results"][3]["decision"] == "pass_untouched"
    assert d["reports"]["keyboards"] == 0
    print("[PASS] sender/shape/generation/SystemDefined rejection")


def test_cursor_and_same_window():
    d, _ = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist", WL,
                 "--cursor-x", "0", "--cursor-y", "0",
                 "--simulate", f"type=mousemove,tap=3,f41=4242,x=100,y=0,{SENDER}",
                 "--simulate", f"type=mousemove,tap=3,f41=4242,x=105,y=0,{SENDER}"])
    reps = [r for r in d["reports"]["reports"] if r["op"] == "pointing"]
    dxs = [r["dx"] for r in reps]
    assert dxs[:4] == [28, 28, 28, 16], dxs
    assert dxs[4:] == [2, 1, 1, 1], dxs
    assert d["reports"]["cursor"] == [105.0, 0.0]

    d, _ = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist", WL,
                 "--cursor-x", "0", "--cursor-y", "0",
                 "--simulate", f"type=mousemove,tap=3,f41=4242,x=10000,y=0,{SENDER}"])
    assert d["reports"]["warps"] == 1
    assert d["reports"]["reports"][0] == {"op": "warp", "x": 10000.0,
                                          "y": 0.0}

    # Same-window fallback / background rejection via --foreground-pid/window.
    base = ["--run", "--once", "--dry-run", "--json", "--whitelist", WL,
            "--foreground-pid", "7000", "--front-most-window", "900",
            "--cursor-x", "0", "--cursor-y", "0"]
    d, _ = jrun(base + ["--simulate",
                        f"type=mousemove,tap=3,f41=4242,f40=7000,f91=900,x=0,y=0,{SENDER}"])
    assert d["results"][0]["decision"] == "relay"
    d, _ = jrun(base + ["--simulate",
                        f"type=mousemove,tap=3,f41=4242,f40=7000,x=0,y=0,{SENDER}"])
    assert d["results"][0]["reason"] == "same_window_unconfirmed"
    assert d["results"][0]["consumed"] is False
    d, _ = jrun(base + ["--simulate",
                        f"type=mousemove,tap=3,f41=4242,f40=8000,f91=900,x=0,y=0,{SENDER}"])
    assert d["results"][0]["reason"] == "directed_f40_background_mouse"
    print("[PASS] cursor convergence/warp + same-window fallback")


def test_safety():
    ev = f"type=keydown,tap=3,f41=4242,keycode=0x00,{SENDER}"
    d, _ = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist", WL,
                 "--simulate-safety", "available=1,password=1",
                 "--simulate", ev])
    r = d["results"][0]
    assert r["decision"] == "safety_deny" and r["reason"] == "safety_password"
    assert r["consumed"] is True and r["safety"] == "deny_password_field"
    assert d["reports"]["keyboards"] == 0
    assert d["status"]["engine"]["counters"]["safety_denials"] == 1

    d, _ = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist", WL,
                 "--simulate-safety", "available=0", "--simulate", ev])
    assert d["results"][0]["reason"] == "safety_unavailable"
    assert d["reports"]["keyboards"] == 0

    d, _ = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist", WL,
                 "--simulate-safety", "available=1,locked=1", "--simulate", ev])
    assert d["results"][0]["reason"] == "safety_screen_locked"

    # Explicit opt-out is recorded as disabled policy.
    d, _ = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist", WL,
                 "--no-safety", "--simulate-safety", "available=1,password=1",
                 "--simulate", ev])
    assert d["results"][0]["decision"] == "relay"
    assert d["status"]["engine"]["safety"]["enabled"] is False
    print("[PASS] SafetyGate password/lock/unavailable denial")


def test_audit():
    work = tempfile.mkdtemp(prefix="gdaudit", dir="/tmp")
    try:
        path = os.path.join(work, "audit.jsonl")
        ev = f"type=keydown,tap=3,f41=4242,keycode=0x00,{SENDER}"
        d, p = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist",
                     WL, "--audit", path, "--simulate", ev])
        assert d["status"]["audit"]["enabled"] is True
        assert d["status"]["audit"]["lines"] == 1
        st = os.stat(path)
        assert (st.st_mode & 0o777) == 0o600, oct(st.st_mode & 0o777)
        with open(path) as f:
            data = f.read()
        assert '"decision":"relay"' in data and '"reason":"ok"' in data
        assert "keycode" not in data and "token" not in data
        assert "com.example.sender" not in data
        no_token_leak(data + p.stdout + p.stderr)

        # Tiny budget drops without writing content.
        small = os.path.join(work, "small.jsonl")
        d, _ = jrun(["--run", "--once", "--dry-run", "--json", "--whitelist",
                     WL, "--audit", small, "--audit-max-bytes", "16",
                     "--simulate", ev])
        assert d["status"]["audit"]["dropped"] >= 1
        assert os.path.getsize(small) == 0
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print("[PASS] audit JSONL 0600/bounded/content-free")


# ---------------------------------------------------------------------------
# Mock GoldendiveHIDBridge socket for real client AUTH/STATUS/KEYBOARD/POINTING/RESET
def finish_reply(ok=1, connected=1, kbd=1, pointing=1, pid=4242):
    return struct.pack("<I8Bi2Q", MAGIC, ok, connected, 1, 1, 0, kbd, pointing,
                       0, pid, 0, 0)


def recv_exact(conn, n):
    buf = b""
    while len(buf) < n:
        chunk = conn.recv(n - len(buf))
        if not chunk:
            return None
        buf += chunk
    return buf


class MockBridge:
    def __init__(self, sock_path, token):
        self.sock_path = sock_path
        self.token = token
        self.ops = []
        self.auth_seen = []
        self.errors = []
        self.stop = False
        self.srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.srv.bind(sock_path)
        os.chmod(sock_path, 0o600)
        self.srv.listen(8)
        self.srv.settimeout(0.2)
        self.thread = threading.Thread(target=self.loop, daemon=True)
        self.thread.start()

    def loop(self):
        while not self.stop:
            try:
                conn, _ = self.srv.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            self.handle(conn)

    def handle(self, conn):
        conn.settimeout(2.0)
        try:
            first = True
            while True:
                req = recv_exact(conn, REQ_LEN)
                if req is None:
                    return
                magic, op, _res, payload = struct.unpack("<IB3s68s", req)
                if magic != MAGIC:
                    self.errors.append("bad_magic")
                    conn.sendall(finish_reply(ok=0))
                    return
                if first:
                    self.auth_seen.append((op, payload[:32]))
                    if op != OP_AUTH or payload[:32] != self.token or any(payload[32:]):
                        self.errors.append("bad_auth")
                        conn.sendall(finish_reply(ok=0))
                        return
                    conn.sendall(finish_reply(ok=1))
                    first = False
                    continue
                self.ops.append((op, payload))
                conn.sendall(finish_reply(ok=1))
        except (BrokenPipeError, ConnectionResetError, socket.timeout):
            pass
        finally:
            conn.close()

    def close(self):
        self.stop = True
        try:
            self.srv.close()
        except OSError:
            pass
        self.thread.join(timeout=2.0)


def make_mock(work, token_bytes):
    sock_path = os.path.join(work, "b.sock")
    endpoint = os.path.join(work, "endpoint")
    token_file = os.path.join(work, "token")
    manifest = os.path.join(work, "manifest.plist")
    with open(endpoint, "w") as f:
        f.write(sock_path)
    os.chmod(endpoint, 0o600)
    with open(token_file, "w") as f:
        f.write(token_bytes.hex() + "\n")
    os.chmod(token_file, 0o600)
    with open(manifest, "wb") as f:
        plistlib.dump({"SDInstallEndpointFile": endpoint,
                       "SDInstallTokenFile": token_file}, f)
    return sock_path, manifest


def test_mock_bridge():
    work = tempfile.mkdtemp(prefix="gdmock", dir="/tmp")
    token_bytes = secrets.token_bytes(32)
    token_hex = token_bytes.hex()
    bridge = None
    try:
        sock_path, manifest = make_mock(work, token_bytes)
        bridge = MockBridge(sock_path, token_bytes)
        common = ["--manifest", manifest, "--allow-same-uid"]

        # --status through mock bridge (AUTH + STATUS).
        d, p = jrun(["--status", "--json"] + common)
        assert d["bridge"]["ready"] is True and d["bridge"]["connected"] is True
        assert d["bridge"]["bridge_pid"] == 4242
        assert len(bridge.auth_seen) == 1 and bridge.auth_seen[0][0] == OP_AUTH
        assert bridge.auth_seen[0][1] == token_bytes
        no_token_leak(p.stdout + p.stderr)

        # Simulation without explicit inject permission is refused before connect.
        auth_before = len(bridge.auth_seen)
        ev = f"type=keydown,tap=3,f41=4242,keycode=0x00,{SENDER}"
        p = run(["--run", "--once", "--json"] + common + [
            "--whitelist", WL, "--simulate", ev], expect_rc=2)
        assert "allow_simulate_inject" in p.stdout
        assert len(bridge.auth_seen) == auth_before

        # Full mocked bridge: AUTH/STATUS/KEYBOARD/POINTING/RESET.
        events = [
            f"type=keydown,tap=3,f41=4242,keycode=0x00,{SENDER}",
            f"type=keyup,tap=3,f41=4242,keycode=0x00,{SENDER}",
            f"type=leftdown,tap=3,f41=4242,{SENDER}",
            f"type=leftup,tap=3,f41=4242,{SENDER}",
        ]
        args = ["--run", "--once", "--json"] + common + [
            "--allow-simulate-inject", "--whitelist", WL,
            "--simulate-safety", "available=1"]
        for ev in events:
            args += ["--simulate", ev]
        d, p = jrun(args)
        assert d["ok"] is True
        assert [r["decision"] for r in d["results"]] == ["relay"] * 4
        ops = [op for op, _ in bridge.ops]
        assert ops[0] == OP_STATUS
        assert ops.count(OP_KEYBOARD) == 2
        assert ops.count(OP_POINTING) == 2
        assert ops[-1] == OP_RESET, ops
        kbd_ops = [pl for op, pl in bridge.ops if op == OP_KEYBOARD]
        assert kbd_ops[0][0] == 1  # report_id
        assert struct.unpack("<H", kbd_ops[0][3:5])[0] == 0x04
        assert struct.unpack("<H", kbd_ops[1][3:5])[0] == 0
        ptr_ops = [pl for op, pl in bridge.ops if op == OP_POINTING]
        b0, dx0, dy0, wy0, wx0 = struct.unpack("<Ibbbb", ptr_ops[0][:8])
        b1, _, _, _, _ = struct.unpack("<Ibbbb", ptr_ops[1][:8])
        assert (b0, dx0, dy0, wy0, wx0) == (1, 0, 0, 0, 0)
        assert b1 == 0
        c = d["status"]["engine"]["counters"]
        assert c["relayed"] == 4 and c["relay_reports"] == 4
        assert c["resets_exit"] == 1
        no_token_leak(p.stdout + p.stderr)
        assert not bridge.errors, bridge.errors
        print("[PASS] mock bridge AUTH/STATUS/KEYBOARD/POINTING/RESET")
    finally:
        if bridge:
            bridge.close()
        shutil.rmtree(work, ignore_errors=True)


def test_mock_bridge_bad_token():
    work = tempfile.mkdtemp(prefix="gdmockbad", dir="/tmp")
    token_bytes = secrets.token_bytes(32)
    bad_hex = "ff" * 32
    bridge = None
    try:
        sock_path, manifest = make_mock(work, bytes.fromhex(bad_hex))
        bridge = MockBridge(sock_path, token_bytes)
        p = run(["--run", "--once", "--json", "--manifest", manifest,
                 "--allow-same-uid", "--allow-simulate-inject",
                 "--whitelist", WL, "--simulate",
                 f"type=keydown,tap=3,f41=4242,keycode=0x00,{SENDER}"],
                expect_rc=2)
        assert "bridge_open_or_auth_failed" in p.stdout
        assert bad_hex not in p.stdout and bad_hex not in p.stderr
        assert "bad_auth" in bridge.errors
        print("[PASS] mock bridge wrong-token fail-closed (no token leak)")
    finally:
        if bridge:
            bridge.close()
        shutil.rmtree(work, ignore_errors=True)


def main():
    test_status()
    test_whitelist_self_flag()
    test_dry_run_keyboard()
    test_sender_shape_rejection()
    test_cursor_and_same_window()
    test_safety()
    test_audit()
    test_mock_bridge()
    test_mock_bridge_bad_token()
    print("test_worker_cli: PASS")


if __name__ == "__main__":
    main()
