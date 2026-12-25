#!/usr/bin/env python3
"""Mock GoldendiveHIDBridge socket test for gd_vhid_client (AUTH-first IPC)."""
import json
import os
import plistlib
import secrets
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading

PROBE = sys.argv[1] if len(sys.argv) > 1 else ".build/macos-input-probe"
MAGIC = 0x53445648
OP_STATUS, OP_POINTING, OP_KEYBOARD, OP_RESET, OP_AUTH = 1, 2, 3, 4, 5
REQ_LEN, REPLY_LEN = 76, 32


def finish_reply(ok=1, connected=1, kbd=1, pointing=1, pid=4242, sent=0, failed=0):
    return struct.pack("<I8Bi2Q", MAGIC, ok, connected, 1, 1, 0, kbd, pointing, 0,
                       pid, sent, failed)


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
                magic, op, _reserved, payload = struct.unpack("<IB3s68s", req)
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


def run_probe(args, expect_ok=None):
    p = subprocess.run([PROBE] + args, capture_output=True, text=True, timeout=20)
    if expect_ok is True and p.returncode != 0:
        raise AssertionError(f"{args} rc={p.returncode}\n{p.stdout}\n{p.stderr}")
    return p


def main():
    work = tempfile.mkdtemp(prefix="gdmock", dir="/tmp")
    sock_path = os.path.join(work, "b.sock")
    endpoint = os.path.join(work, "endpoint")
    token_file = os.path.join(work, "token")
    manifest = os.path.join(work, "manifest.plist")
    token_bytes = secrets.token_bytes(32)
    token_hex = token_bytes.hex()
    bridge = None
    try:
        with open(endpoint, "w") as f:
            f.write(sock_path)
        os.chmod(endpoint, 0o600)
        with open(token_file, "w") as f:
            f.write(token_hex + "\n")
        os.chmod(token_file, 0o600)
        with open(manifest, "wb") as f:
            plistlib.dump({"SDInstallEndpointFile": endpoint,
                           "SDInstallTokenFile": token_file}, f)
        bridge = MockBridge(sock_path, token_bytes)

        p = run_probe(["status", "--manifest", manifest, "--allow-same-uid", "--json"], True)
        st = json.loads(p.stdout)
        assert st["bridge"]["bridge_ok"] is True
        assert st["bridge"]["connected"] is True
        assert st["bridge"]["kbd_ready"] is True
        assert st["bridge"]["pointing_ready"] is True
        assert st["bridge"]["bridge_pid"] == 4242
        assert len(bridge.auth_seen) == 1 and bridge.auth_seen[0][0] == OP_AUTH
        assert bridge.auth_seen[0][1] == token_bytes
        assert token_hex not in p.stdout and token_hex not in p.stderr
        assert any(op == OP_STATUS for op, _ in bridge.ops)

        p = run_probe(["inject", "--path", "vhid.pointing", "--manifest", manifest,
                       "--allow-same-uid", "--dx", "0", "--dy", "0",
                       "--buttons", "0", "--wheel-y", "0", "--json"], True)
        d = json.loads(p.stdout)
        assert d["ok"] is True and d["status"] == "ok"
        assert bridge.ops[-1][0] == OP_POINTING
        buttons, dx, dy, vy, vx = struct.unpack("<Ibbbb", bridge.ops[-1][1][:8])
        assert (buttons, dx, dy, vy, vx) == (0, 0, 0, 0, 0)

        p = run_probe(["inject", "--path", "vhid.keyboard", "--manifest", manifest,
                       "--allow-same-uid", "--keycode", "0x00", "--hold-ms", "10",
                       "--json"], True)
        d = json.loads(p.stdout)
        assert d["ok"] is True and d["status"] == "ok"
        kbd_ops = [pl for op, pl in bridge.ops if op == OP_KEYBOARD]
        assert len(kbd_ops) == 2, kbd_ops
        rid, mods, reserved = kbd_ops[0][0], kbd_ops[0][1], kbd_ops[0][2]
        key0 = struct.unpack("<H", kbd_ops[0][3:5])[0]
        assert (rid, mods, reserved, key0) == (1, 0, 0, 0x04)
        assert struct.unpack("<H", kbd_ops[1][3:5])[0] == 0

        # Wrong token: bridge rejects AUTH; client fails closed and never logs token.
        bad_hex = ("ff" * 32)
        with open(token_file, "w") as f:
            f.write(bad_hex)
        p = run_probe(["status", "--manifest", manifest, "--allow-same-uid", "--json"], False)
        assert p.returncode != 0
        assert bad_hex not in p.stdout and bad_hex not in p.stderr
        assert "bridge_open_or_auth_failed" in p.stdout
        assert "bad_auth" in bridge.errors

        # Same-uid override absent: root daemon requirement rejects mock peer.
        p = run_probe(["status", "--manifest", manifest, "--json"], False)
        assert p.returncode != 0
        assert "bridge_open_or_auth_failed" in p.stdout
        print("[PASS] mock bridge AUTH/STATUS/POINTING/KEYBOARD + fail-closed")
    finally:
        if bridge:
            bridge.close()
        shutil.rmtree(work, ignore_errors=True)
        if os.path.exists(sock_path):
            try:
                os.unlink(sock_path)
            except OSError:
                pass
    print("test_vhid_client_mock: PASS")


if __name__ == "__main__":
    main()
