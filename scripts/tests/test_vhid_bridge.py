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


def check(condition, message):
    if not condition:
        raise AssertionError(message)


def request(sock, magic, op):
    payload = struct.pack(REQ_FMT, magic, op, b"\0\0\0", b"\0" * 68)
    check(len(payload) == 76, "request must be 76 bytes")
    sock.sendall(payload)
    raw = b""
    while len(raw) < 32:
        chunk = sock.recv(32 - len(raw))
        check(chunk, "socket closed before 32-byte reply")
        raw += chunk
    return struct.unpack(REP_FMT, raw)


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
    check(res.returncode == 0 and "--once" in res.stderr and "--allow-uid" in res.stderr,
          f"--help failed: {res.returncode} {res.stderr}")
    res = subprocess.run([str(binary), "--allow-uid", "abc"], text=True, capture_output=True, timeout=10)
    check(res.returncode != 0 and "Invalid --allow-uid" in res.stderr, "bad uid must be rejected")
    res = subprocess.run([str(binary), "--bogus"], text=True, capture_output=True, timeout=10)
    check(res.returncode != 0 and "Unknown option" in res.stderr, "unknown option must be rejected")

    sock = tmp / "once.sock"
    ep = tmp / "once.endpoint"
    log = tmp / "once.log"
    res = subprocess.run([
        str(binary), "--once",
        "--bridge-sock", str(sock),
        "--endpoint-file", str(ep),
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
    proc = subprocess.Popen([
        str(binary),
        "--bridge-sock", str(sock_path),
        "--endpoint-file", str(ep),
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

        client = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        client.settimeout(5)
        client.connect(str(sock_path))
        try:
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
