#!/usr/bin/env python3
"""End-to-end JSONL smoke test for the GoldendiveNative helper executable."""

import json
import os
import select
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_BINARY = ROOT / ".build" / "debug" / "GoldendiveNative"
TOKEN_ENV = "GOLDENDIVE_HELPER_TOKEN"
MAX_LINE = 1_048_576


def run_helper(binary, payload, token=None):
    env = os.environ.copy()
    env.pop(TOKEN_ENV, None)
    if token is not None:
        env[TOKEN_ENV] = token
    return subprocess.run(
        [str(binary)],
        input=payload,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        env=env,
        timeout=15,
    )


def decode_replies(proc, label):
    assert proc.returncode == 0, (
        f"{label}: exit={proc.returncode} stderr={proc.stderr.decode('utf-8', 'replace')!r}"
    )
    stdout = proc.stdout.decode("utf-8")
    if stdout:
        assert stdout.endswith("\n"), f"{label}: stdout must be newline-terminated"
    replies = []
    for raw in stdout.splitlines():
        obj = json.loads(raw)
        assert isinstance(obj, dict), f"{label}: reply is not an object: {raw}"
        assert isinstance(obj.get("ok"), bool), f"{label}: ok must be bool: {raw}"
        assert isinstance(obj.get("id"), int) and not isinstance(obj.get("id"), bool), (
            f"{label}: id must be integer: {raw}"
        )
        replies.append(obj)
    return replies, proc.stderr.decode("utf-8", "replace")


def expect(condition, message):
    if not condition:
        raise AssertionError(message)


def scenario_dev_mode(binary):
    lines = [
        b'{"id":1,"op":"ping"}\n',
        b'{"id":2,"op":"health"}\n',
        b'{"id":3,"op":"reset"}\n',
        b'{"id":4,"op":"reset"}\n',
        b'{"id":5,"op":"shutdown"}\n',
    ]
    proc = run_helper(binary, b"".join(lines))
    replies, stderr = decode_replies(proc, "dev")
    expect(len(replies) == 5, f"dev: expected 5 replies, got {len(replies)}")
    ping, health, reset1, reset2, shutdown = replies

    expect(ping["id"] == 1 and ping["ok"] is True and ping.get("pong") is True, "ping failed")
    expect(isinstance(ping.get("pid"), int) and ping["pid"] > 0, "ping pid invalid")
    expect(isinstance(ping.get("version"), str) and ping["version"], "ping version invalid")
    expect(ping.get("auth_required") is False, "dev ping must report auth_required=false")
    expect(isinstance(ping.get("accessibility"), bool), "ping accessibility not bool")
    expect(isinstance(ping.get("screenRecording"), bool), "ping screenRecording not bool")
    expect("code" not in ping and "error" not in ping, "ping must omit code/error")

    expect(health["id"] == 2 and health["ok"] is True, "health failed")
    expect("pong" not in health, "health must not contain pong")
    expect(health.get("pid") == ping["pid"], "health pid mismatch")
    expect(health.get("version") == ping["version"], "health version mismatch")
    expect(health.get("auth_required") is False, "dev health auth_required invalid")
    expect(isinstance(health.get("accessibility"), bool), "health accessibility not bool")
    expect(isinstance(health.get("screenRecording"), bool), "health screenRecording not bool")

    expect(reset1["id"] == 3 and reset1["ok"] is True and reset1.get("reset") is True, "reset failed")
    expect(reset1.get("reset_count") == 1, "reset_count should be 1")
    expect(reset1.get("cleared_requests") == 2, "reset should clear 2 requests")
    expect(reset1.get("cleared_auth_failures") == 0, "reset auth failure count should be 0")
    expect(reset2["id"] == 4 and reset2.get("reset_count") == 2, "second reset_count invalid")
    expect(reset2.get("cleared_requests") == 0, "second reset should clear 0 requests")
    expect(shutdown["id"] == 5 and shutdown["ok"] is True and shutdown.get("shutdown") is True, "shutdown failed")
    expect(shutdown.get("pid") == ping["pid"], "shutdown pid mismatch")
    expect("goldendive-native:" in stderr and "auth_required=false" in stderr, "missing dev stderr diagnostics")

    # EOF without shutdown exits cleanly and emits the reply.
    eof_proc = run_helper(binary, b'{"id":9,"op":"ping"}\n')
    eof_replies, _ = decode_replies(eof_proc, "eof")
    expect(len(eof_replies) == 1 and eof_replies[0]["id"] == 9 and eof_replies[0]["ok"] is True, "EOF ping failed")
    print("PASS dev-mode ping/health/reset/shutdown/eof")


def scenario_auth(binary):
    token = "smoke-token-9f3c"
    lines = [
        b'{"id":1,"op":"ping"}\n',
        b'{"id":2,"op":"ping","auth":"wrong-token"}\n',
        b'{"id":3,"op":"reset","auth":"wrong-token"}\n',
        b'{"id":4,"op":"ping","auth":"smoke-token-9f3c"}\n',
        b'{"id":5,"op":"health","auth":"smoke-token-9f3c"}\n',
        b'not json\n',
        b'{"id":6,"op":"shutdown","auth":"smoke-token-9f3c"}\n',
    ]
    proc = run_helper(binary, b"".join(lines), token=token)
    replies, stderr = decode_replies(proc, "auth")
    expect(len(replies) == 7, f"auth: expected 7 replies, got {len(replies)}")
    for index, expected_id in enumerate([1, 2, 3]):
        reply = replies[index]
        expect(reply["id"] == expected_id, f"auth: reply {index} id mismatch")
        expect(reply["ok"] is False, f"auth: reply {index} must fail")
        expect(reply.get("code") == "auth_failed", f"auth: reply {index} code invalid")
        expect(str(reply.get("error", "")).startswith("auth_failed:"), "auth error prefix missing")
    ping, health = replies[3], replies[4]
    expect(ping["id"] == 4 and ping["ok"] is True and ping.get("auth_required") is True, "authed ping failed")
    expect(health["id"] == 5 and health["ok"] is True and health.get("auth_required") is True, "authed health failed")
    malformed = replies[5]
    expect(malformed["id"] == 0 and malformed["ok"] is False, "malformed reply invalid")
    expect(malformed.get("code") == "invalid_args", "malformed with token should be invalid_args")
    shutdown = replies[6]
    expect(shutdown["id"] == 6 and shutdown["ok"] is True and shutdown.get("shutdown") is True, "authed shutdown failed")
    combined = proc.stdout.decode("utf-8", "replace") + stderr
    expect(token not in combined, "auth token leaked to stdout/stderr")
    expect("wrong-token" not in proc.stdout.decode("utf-8", "replace"), "wrong token echoed")
    expect("auth_required=true" in stderr, "missing auth stderr diagnostic")
    print("PASS auth missing/wrong/correct+malformed")


def scenario_malformed_and_ops(binary):
    prefix = b'{"id":14,"op":"ping","pad":"'
    suffix = b'"}'
    exact_limit = prefix + (b"a" * (MAX_LINE - len(prefix) - len(suffix))) + suffix
    expect(len(exact_limit) == MAX_LINE, "exact-limit request construction failed")
    oversized = b'{"id":15,"op":"ping","pad":"' + (b"a" * MAX_LINE) + b'"}\n'
    lines = [
        b"\n",
        b"   \n",
        b"not json\n",
        b"[]\n",
        b'{"op":"ping"}\n',
        b'{"id":-1,"op":"ping"}\n',
        b'{"id":true,"op":"ping"}\n',
        b'{"id":6,"op":42}\n',
        b'{"id":7}\n',
        b"\xff\xfe\n",
        b'{"id":8,"op":"bogus"}\n',
        b'{"id":9,"op":"ax"}\n',
        b'{"id":10,"op":"frame"}\n',
        b'{"id":11,"op":"act"}\n',
        b'{"id":12,"op":"query"}\n',
        b'{"id":13,"op":"hash"}\n',
        exact_limit + b"\n",
        oversized,
        b'{"id":16,"op":"ping"}\n',
        b'{"id":17,"op":"shutdown"}\n',
    ]
    proc = run_helper(binary, b"".join(lines))
    replies, stderr = decode_replies(proc, "malformed")
    expect(len(replies) == 18, f"malformed: expected 18 replies, got {len(replies)}")

    expected_invalid = [
        (0, "malformed JSON"),
        (0, "JSON object"),
        (0, "missing or invalid id"),
        (0, "missing or invalid id"),
        (0, "missing or invalid id"),
        (6, "missing or invalid op"),
        (7, "missing or invalid op"),
        (0, "UTF-8"),
    ]
    for index, (expected_id, needle) in enumerate(expected_invalid):
        reply = replies[index]
        expect(reply["id"] == expected_id, f"malformed[{index}]: id expected {expected_id}, got {reply['id']}")
        expect(reply["ok"] is False and reply.get("code") == "invalid_args", f"malformed[{index}]: code invalid")
        expect(needle in str(reply.get("error", "")), f"malformed[{index}]: error missing {needle!r}")

    unsupported = replies[8]
    expect(unsupported["id"] == 8 and unsupported.get("code") == "unsupported", "unknown op must be unsupported")
    for offset, op in enumerate(["ax", "frame", "act", "query", "hash"]):
        reply = replies[9 + offset]
        expect(reply["id"] == 9 + offset, f"{op}: id mismatch")
        expect(reply["ok"] is False and reply.get("code") == "unimplemented", f"{op}: must be unimplemented")
        expect(str(reply.get("error", "")).startswith("unimplemented:"), f"{op}: error prefix missing")
        expect(set(reply.keys()) == {"id", "ok", "code", "error"}, f"{op}: unexpected payload fields")

    exact_reply = replies[14]
    expect(exact_reply["id"] == 14 and exact_reply["ok"] is True, "exact 1 MiB line must be accepted")

    oversized_reply = replies[15]
    expect(oversized_reply["id"] == 0 and oversized_reply["ok"] is False, "oversized reply invalid")
    expect(oversized_reply.get("code") == "invalid_args", "oversized code invalid")
    expect("exceeds" in str(oversized_reply.get("error", "")), "oversized error missing limit")

    recovered = replies[16]
    expect(recovered["id"] == 16 and recovered["ok"] is True and recovered.get("pong") is True, "recovery ping failed")
    shutdown = replies[17]
    expect(shutdown["id"] == 17 and shutdown["ok"] is True and shutdown.get("shutdown") is True, "shutdown failed")
    expect("stderr" not in proc.stdout.decode("utf-8", "replace"), "stdout must not contain diagnostics")
    expect("goldendive-native:" in stderr, "expected diagnostics on stderr")
    print("PASS malformed/non-utf8/oversized/unknown/unimplemented/recovery")


def scenario_interactive(binary):
    token = "interactive-token"
    env = os.environ.copy()
    env.pop(TOKEN_ENV, None)
    env[TOKEN_ENV] = token
    proc = subprocess.Popen(
        [str(binary)],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        env=env,
    )
    try:
        proc.stdin.write(b'{"id":21,"op":"ping","auth":"interactive-token"}\n')
        proc.stdin.flush()
        ready, _, _ = select.select([proc.stdout], [], [], 3)
        expect(bool(ready), "interactive: no reply within 3s (buffering or read deadlock)")
        first = json.loads(proc.stdout.readline())
        expect(first["id"] == 21 and first["ok"] is True, "interactive ping failed")
        proc.stdin.write(b'{"id":22,"op":"shutdown","auth":"interactive-token"}\n')
        proc.stdin.flush()
        second = json.loads(proc.stdout.readline())
        expect(second["id"] == 22 and second.get("shutdown") is True, "interactive shutdown failed")
        proc.stdin.close()
        expect(proc.wait(timeout=3) == 0, "interactive: non-zero exit")
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()
    print("PASS interactive unbuffered exchange")


def main():
    binary = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_BINARY
    if not binary.is_file():
        print(f"helper binary not found: {binary} (run `make build` first)", file=sys.stderr)
        return 2
    for scenario in (
        scenario_dev_mode,
        scenario_auth,
        scenario_malformed_and_ops,
        scenario_interactive,
    ):
        scenario(binary)
    print("ALL SMOKE TESTS PASSED")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except AssertionError as error:
        print(f"SMOKE FAILURE: {error}", file=sys.stderr)
        sys.exit(1)
