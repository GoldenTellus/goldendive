#!/usr/bin/env python3
"""Compile + non-root protocol smoke test for GoldendiveHIDBridge (macOS arm64)."""

import os
import platform
import shutil
import signal
import socket
import stat
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BRIDGE_DIR = ROOT / "native" / "vhid-bridge"
MAGIC = 0x53445648
REQ_FMT = "<IB3s68s"
REP_FMT = "<I8BiQQ"
STATUS_OP = 1
POINTING_OP = 2
RESET_OP = 4
AUTH_OP = 5
TOKEN_HEX = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"


def check(condition, message):
    if not condition:
        raise AssertionError(message)


def request(sock, magic, op, raw_payload=None):
    if raw_payload is None:
        raw_payload = b"\0" * 68
    payload = struct.pack(REQ_FMT, magic, op, b"\0\0\0", raw_payload)
    check(len(payload) == 76, "request must be 76 bytes")
    try:
        sock.sendall(payload)
    except (BrokenPipeError, ConnectionResetError):
        return None
    raw = b""
    while len(raw) < 32:
        try:
            chunk = sock.recv(32 - len(raw))
        except ConnectionResetError:
            break
        if not chunk:
            break
        raw += chunk
    check(len(raw) in (0, 32), f"expected 0 or 32 reply bytes, got {len(raw)}")
    if not raw:
        return None
    return struct.unpack(REP_FMT, raw)


def write_token(path):
    path.write_text(TOKEN_HEX + "\n")
    path.chmod(0o600)
    return path


def auth(sock, token_bytes):
    return request(sock, MAGIC, AUTH_OP, token_bytes + b"\0" * (68 - len(token_bytes)))


def wait_for(cond, timeout=5.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if cond():
            return True
        time.sleep(0.05)
    return False


def compile_bridge(tmp):
    binary = tmp / "GoldendiveHIDBridge"
    res = subprocess.run(
        ["make", "-C", str(BRIDGE_DIR), f"BIN={binary}"],
        text=True, capture_output=True, timeout=120,
    )
    check(res.returncode == 0, f"bridge compile failed: {res.stdout}{res.stderr}")
    return binary


def test_arg_modes(binary, tmp):
    res = subprocess.run([str(binary), "--help"], text=True, capture_output=True, timeout=10)
    check(res.returncode == 0 and "--once" in res.stderr and "--allow-uid" in res.stderr
          and "--auth-token-file" in res.stderr,
          f"--help failed: {res.returncode} {res.stderr}")
    res = subprocess.run([str(binary), "--allow-uid", "abc"], text=True, capture_output=True, timeout=10)
    check(res.returncode != 0 and "Invalid --allow-uid" in res.stderr, "bad uid must be rejected")
    res = subprocess.run([str(binary), "--bogus"], text=True, capture_output=True, timeout=10)
    check(res.returncode != 0 and "Unknown option" in res.stderr, "unknown option must be rejected")

    sock = tmp / "once.sock"
    ep = tmp / "once.endpoint"
    log = tmp / "once.log"
    token = write_token(tmp / "once.token")
    # Missing token must fail closed.
    res = subprocess.run([
        str(binary), "--once", "--bridge-sock", str(sock), "--endpoint-file", str(ep),
        "--log", str(log), "--karabiner-sock", str(tmp / "missing.sock"),
    ], text=True, capture_output=True, timeout=15)
    check(res.returncode != 0 and "--auth-token-file" in res.stderr,
          f"missing token must fail closed: {res.returncode} {res.stderr}")
    # Group/other-readable token and symlink token must be rejected.
    bad = tmp / "bad.token"
    bad.write_text(TOKEN_HEX + "\n")
    bad.chmod(0o644)
    res = subprocess.run([str(binary), "--once", "--auth-token-file", str(bad)],
                         text=True, capture_output=True, timeout=15)
    check(res.returncode != 0 and "0600" in res.stderr, "0644 token must be rejected")
    link = tmp / "link.token"
    link.symlink_to(token)
    res = subprocess.run([str(binary), "--once", "--auth-token-file", str(link)],
                         text=True, capture_output=True, timeout=15)
    check(res.returncode != 0, "symlink token must be rejected")
    res = subprocess.run([
        str(binary), "--once",
        "--bridge-sock", str(sock),
        "--endpoint-file", str(ep),
        "--auth-token-file", str(token),
        "--log", str(log),
        "--karabiner-sock", str(tmp / "missing.sock"),
    ], text=True, capture_output=True, timeout=15)
    check(res.returncode == 0, f"--once failed: {res.returncode} {res.stderr}")
    check("ok: GoldendiveHIDBridge --once" in res.stdout, f"unexpected --once output: {res.stdout!r}")
    check(not sock.exists() and not ep.exists(), "--once must clean up socket/endpoint")
    check("bridge listening" in log.read_text(), "--once must log startup")


def test_runtime_protocol(binary, tmp):
    sock_path = tmp / "b.sock"
    ep = tmp / "endpoint"
    log = tmp / "bridge.log"
    token = write_token(tmp / "bridge.token")
    proc = subprocess.Popen([
        str(binary),
        "--bridge-sock", str(sock_path),
        "--endpoint-file", str(ep),
        "--auth-token-file", str(token),
        "--log", str(log),
        "--karabiner-sock", str(tmp / "no-karabiner.sock"),
        "--allow-uid", str(os.getuid()),
    ], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        check(wait_for(lambda: sock_path.exists() and ep.exists()), "bridge did not become ready")
        for path in (sock_path, ep):
            mode = stat.S_IMODE(path.stat().st_mode)
            check(mode == 0o600, f"{path.name} mode must be 0600, got {oct(mode)}")
            check(path.stat().st_uid == os.getuid(), f"{path.name} owner must be current uid")
        check(ep.read_text().strip() == str(sock_path), "endpoint must point at the bridge socket")

        # Unauthenticated STATUS must be rejected and the connection closed.
        client = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        client.settimeout(5)
        client.connect(str(sock_path))
        try:
            rep = request(client, MAGIC, STATUS_OP)
            check(rep is not None and rep[0] == MAGIC and rep[1] == 0,
                  "unauthenticated STATUS must fail")
            rep = request(client, MAGIC, STATUS_OP)
            check(rep is None, "unauthenticated connection must be closed")
        finally:
            client.close()

        # Wrong token must fail and close.
        client = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        client.settimeout(5)
        client.connect(str(sock_path))
        try:
            rep = auth(client, b"\xff" * 32)
            check(rep is not None and rep[0] == MAGIC and rep[1] == 0, "wrong token must fail")
            rep = request(client, MAGIC, STATUS_OP)
            check(rep is None, "wrong-token connection must be closed")
        finally:
            client.close()

        # Non-zero tail bytes in AUTH payload must fail.
        client = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        client.settimeout(5)
        client.connect(str(sock_path))
        try:
            payload = bytes.fromhex(TOKEN_HEX) + b"\0" * 35 + b"\x01"
            rep = request(client, MAGIC, AUTH_OP, payload)
            check(rep is not None and rep[0] == MAGIC and rep[1] == 0, "dirty AUTH tail must fail")
        finally:
            client.close()

        client = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        client.settimeout(5)
        client.connect(str(sock_path))
        try:
            rep = auth(client, bytes.fromhex(TOKEN_HEX))
            check(rep is not None and rep[0] == MAGIC and rep[1] == 1, "valid AUTH must succeed")

            magic, ok, connected, *_rest, pid, sent, failed = request(client, MAGIC, STATUS_OP)
            check(magic == MAGIC and ok == 1, "STATUS must succeed")
            check(connected == 0 and pid == proc.pid and sent == 0 and failed == 0,
                  f"unexpected STATUS reply: pid={pid} proc={proc.pid} connected={connected}")

            magic, ok, *_ = request(client, 0xDEADBEEF, STATUS_OP)
            check(magic == MAGIC and ok == 0, "bad magic must be rejected")

            magic, ok, _conn, _da, _dc, _vm, _kbd, _pt, _res, pid, sent, failed = request(
                client, MAGIC, POINTING_OP)
            check(magic == MAGIC and ok == 0 and failed == 1 and sent == 0 and pid == proc.pid,
                  "POINTING without driver must fail and bump reports_failed")

            magic, ok, *_rest = request(client, MAGIC, RESET_OP)
            check(magic == MAGIC and ok == 0, "RESET without driver must report failure")
        finally:
            client.close()
    finally:
        proc.send_signal(signal.SIGTERM)
        try:
            out, err = proc.communicate(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()
            out, err = proc.communicate()
        check(proc.returncode == 0, f"bridge exit={proc.returncode} stderr={err!r}")

    check(not sock_path.exists(), "socket must be removed on shutdown")
    log_text = log.read_text()
    check("GoldendiveHIDBridge starting" in log_text, "startup log missing")
    check("waiting for Karabiner daemon" in log_text, "karabiner wait log missing")
    check("audit: auth ok" in log_text, "auth success audit log missing")
    check("audit: auth failed" in log_text, "auth failure audit log missing")
    check("unauthenticated" in log_text, "unauthenticated rejection audit log missing")


def main():
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        print("SKIP: requires macOS arm64")
        return
    tmp = Path(tempfile.mkdtemp(prefix="gd-vhid-test-"))
    tmp.chmod(0o700)
    try:
        binary = compile_bridge(tmp)
        archs = subprocess.run(["lipo", "-archs", str(binary)], text=True,
                               capture_output=True, timeout=10).stdout.strip()
        check("arm64" in archs, f"expected arm64 binary, got {archs!r}")
        test_arg_modes(binary, tmp)
        test_runtime_protocol(binary, tmp)
        print("PASS bridge compile + non-root protocol smoke")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    try:
        main()
    except AssertionError as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        sys.exit(1)
