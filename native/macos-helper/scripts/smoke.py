#!/usr/bin/env python3
"""End-to-end JSONL smoke test for the GoldendiveNative helper executable."""

import json
import os
import select
import shutil
import socket
import stat
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_BINARY = ROOT / ".build" / "debug" / "GoldendiveNative"
TOKEN_ENV = "GOLDENDIVE_HELPER_TOKEN"
MAX_LINE = 1_048_576
HELPER_ARGS = []


def run_helper(binary, payload, token=None):
    env = os.environ.copy()
    env.pop(TOKEN_ENV, None)
    if token is not None:
        env[TOKEN_ENV] = token
    return subprocess.run(
        [str(binary), *HELPER_ARGS],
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
        b'{"id":4,"op":"ax","app":"Finder"}\n',
        b'{"id":5,"op":"ping","auth":"smoke-token-9f3c"}\n',
        b'{"id":6,"op":"health","auth":"smoke-token-9f3c"}\n',
        b'not json\n',
        b'{"id":7,"op":"shutdown","auth":"smoke-token-9f3c"}\n',
    ]
    proc = run_helper(binary, b"".join(lines), token=token)
    replies, stderr = decode_replies(proc, "auth")
    expect(len(replies) == 8, f"auth: expected 8 replies, got {len(replies)}")
    for index, expected_id in enumerate([1, 2, 3, 4]):
        reply = replies[index]
        expect(reply["id"] == expected_id, f"auth: reply {index} id mismatch")
        expect(reply["ok"] is False, f"auth: reply {index} must fail")
        expect(reply.get("code") == "auth_failed", f"auth: reply {index} code invalid")
        expect(str(reply.get("error", "")).startswith("auth_failed:"), "auth error prefix missing")
    ping, health = replies[4], replies[5]
    expect(ping["id"] == 5 and ping["ok"] is True and ping.get("auth_required") is True, "authed ping failed")
    expect(health["id"] == 6 and health["ok"] is True and health.get("auth_required") is True, "authed health failed")
    malformed = replies[6]
    expect(malformed["id"] == 0 and malformed["ok"] is False, "malformed reply invalid")
    expect(malformed.get("code") == "invalid_args", "malformed with token should be invalid_args")
    shutdown = replies[7]
    expect(shutdown["id"] == 7 and shutdown["ok"] is True and shutdown.get("shutdown") is True, "authed shutdown failed")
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
    missing_app = replies[9]
    expect(missing_app["id"] == 9 and missing_app.get("code") == "invalid_args", "ax without app must be invalid_args")
    expect(str(missing_app.get("error", "")).startswith("invalid_args:"), "ax missing app error prefix")
    for offset, op in enumerate(["frame", "act", "query", "hash"]):
        reply = replies[10 + offset]
        expect(reply["id"] == 10 + offset, f"{op}: id mismatch")
        expect(reply["ok"] is False and reply.get("code") == "invalid_args", f"{op}: must require app")
        expect(str(reply.get("error", "")).startswith("invalid_args:"), f"{op}: error prefix missing")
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
    print("PASS malformed/non-utf8/oversized/unknown/invalid-args/recovery")


def scenario_audio_ops(binary):
    """Non-hardware audio/TTS ops: status/voices/validation only (never starts capture or speaks)."""
    lines = [
        b'{"id":1,"op":"audio.status"}\n',
        b'{"id":2,"op":"tts.voices","language":"en","limit":1}\n',
        b'{"id":3,"op":"audio.play"}\n',
        b'{"id":4,"op":"tts.speak","text":"   "}\n',
        b'{"id":5,"op":"audio.stop"}\n',
        b'{"id":6,"op":"audio.mute","muted":"yes"}\n',
        b'{"id":7,"op":"shutdown"}\n',
    ]
    proc = run_helper(binary, b"".join(lines))
    replies, _ = decode_replies(proc, "audio")
    expect(len(replies) == 7, f"audio: expected 7 replies, got {len(replies)}")
    status = replies[0]
    expect(status["id"] == 1 and status["ok"] is True, f"audio.status failed: {status}")
    expect(status.get("source") == "AVFoundation", f"audio.status source: {status}")
    permissions = status.get("permissions") or {}
    expect(permissions.get("microphone") in ("granted", "denied", "undetermined", "restricted"), "audio permission invalid")
    expect(isinstance(permissions.get("granted"), bool), "audio permission granted must be bool")
    capture = status.get("capture") or {}
    expect(capture.get("state") == "idle" and capture.get("active") is False, "audio capture must be idle")
    expect(capture.get("sample_rate") == 24000 and capture.get("frame_samples") == 480, "audio capture format invalid")
    playback = status.get("playback") or {}
    expect(playback.get("state") == "idle" and playback.get("muted") is False, "audio playback must be idle/unmuted")
    speech = status.get("speech") or {}
    expect(speech.get("speaking") is False and speech.get("speech_fallback") is True, "audio speech status invalid")
    expect(isinstance(speech.get("voice_count"), int), "audio voice_count invalid")
    expect("code" not in status and "error" not in status, "audio.status must omit code/error")

    voices = replies[1]
    expect(voices["id"] == 2 and voices["ok"] is True, f"tts.voices failed: {voices}")
    expect(isinstance(voices.get("voices"), list) and len(voices["voices"]) <= 1, "tts.voices limit not applied")
    expect(isinstance(voices.get("total"), int) and voices["total"] >= voices["count"], "tts.voices counts invalid")

    missing_pcm = replies[2]
    expect(missing_pcm["id"] == 3 and missing_pcm.get("code") == "invalid_args", "audio.play must require pcm")
    expect(set(missing_pcm.keys()) == {"id", "ok", "code", "error"}, "audio.play error must omit payload")
    empty_text = replies[3]
    expect(empty_text["id"] == 4 and empty_text.get("code") == "invalid_args", "tts.speak must reject empty text")
    stop = replies[4]
    expect(stop["id"] == 5 and stop["ok"] is True and stop.get("stopped") is False, f"audio.stop idle failed: {stop}")
    bad_mute = replies[5]
    expect(bad_mute["id"] == 6 and bad_mute.get("code") == "invalid_args", "audio.mute must validate muted")
    shutdown = replies[6]
    expect(shutdown["id"] == 7 and shutdown["ok"] is True and shutdown.get("shutdown") is True, "audio shutdown failed")
    print("PASS audio.status/tts.voices/validation")


def validate_ax_payload(reply):
    expect(reply["ok"] is True, "ax success reply must be ok")
    expect("code" not in reply and "error" not in reply, "ax success must omit code/error")
    text = reply.get("text")
    expect(isinstance(text, str) and text, "ax text must be non-empty string")
    expect(len(text) <= 300_000, f"ax text too long: {len(text)}")
    capture_id = reply.get("capture_id")
    expect(
        isinstance(capture_id, str) and capture_id.startswith("c") and capture_id[1:].isdigit(),
        "ax capture_id invalid",
    )
    table = reply.get("table")
    expect(
        isinstance(table, str) and table.startswith("t") and table[1:].isdigit(),
        "ax table invalid",
    )
    expect(isinstance(reply.get("app"), str) and reply["app"], "ax app invalid")
    pid = reply.get("pid")
    expect(isinstance(pid, int) and not isinstance(pid, bool) and pid > 0, "ax pid invalid")
    expect(isinstance(reply.get("truncated"), bool), "ax truncated must be bool")
    elements = reply.get("elements")
    expect(isinstance(elements, list) and len(elements) <= 150, "ax elements must be a list <=150")
    expect(reply.get("element_count") == len(elements), "ax element_count mismatch")
    if "frame" in reply:
        frame = reply["frame"]
        expect(isinstance(frame, list) and len(frame) == 2, "ax frame must be [w,h]")
        for value in frame:
            expect(
                isinstance(value, int) and not isinstance(value, bool) and value >= 0,
                "ax frame value invalid",
            )
    seen_n = set()
    for index, element in enumerate(elements):
        expect(isinstance(element, dict), f"ax element {index} is not an object")
        role = element.get("role")
        expect(isinstance(role, str) and role, f"ax element {index} role invalid")
        expect(
            "secure" not in role.lower() and "password" not in role.lower(),
            f"ax element {index} leaked secure role",
        )
        expect("value" not in element, f"ax element {index} must not include value")
        n = element.get("n")
        expect(isinstance(n, int) and not isinstance(n, bool) and n >= 1, f"ax element {index} n invalid")
        expect(n not in seen_n, f"ax element {index} duplicate n")
        seen_n.add(n)
        for key in ("x", "y", "w", "h"):
            value = element.get(key)
            expect(isinstance(value, int) and not isinstance(value, bool), f"ax element {index} {key} invalid")
        for key in ("title", "label", "placeholder", "id", "help", "ancestor", "dialog", "layer"):
            if key in element:
                expect(isinstance(element[key], str), f"ax element {index} {key} must be string")
        for key in ("enabled", "can_type"):
            if key in element:
                expect(isinstance(element[key], bool), f"ax element {index} {key} must be bool")


def scenario_ax(binary):
    probe = run_helper(binary, b'{"id":1,"op":"ping"}\n{"id":2,"op":"shutdown"}\n')
    probe_replies, _ = decode_replies(probe, "ax-probe")
    accessibility = bool(probe_replies[0].get("accessibility"))
    lines = [
        b'{"id":1,"op":"ax"}\n',
        b'{"id":2,"op":"ax","app":123}\n',
        b'{"id":3,"op":"ax","app":""}\n',
        b'{"id":4,"op":"ax","app":"Goldendive-Smoke-No-Such-App"}\n',
    ]
    proc = run_helper(binary, b"".join(lines))
    replies, _ = decode_replies(proc, "ax-errors")
    expect(len(replies) == 4, "ax-errors: expected 4 replies")
    for index in (0, 1, 2):
        reply = replies[index]
        expect(reply["ok"] is False and reply.get("code") == "invalid_args", f"ax invalid args[{index}]")
        expect(set(reply.keys()) == {"id", "ok", "code", "error"}, f"ax invalid args[{index}] keys")
    unknown = replies[3]
    expected_code = "not_found" if accessibility else "permission"
    expect(
        unknown["ok"] is False and unknown.get("code") == expected_code,
        f"ax unknown app expected {expected_code}, got {unknown}",
    )
    expect(set(unknown.keys()) == {"id", "ok", "code", "error"}, "ax error must not carry payload")
    expect(str(unknown.get("error", "")).startswith(expected_code + ":"), "ax error prefix missing")
    if not accessibility:
        follow = run_helper(binary, b'{"id":5,"op":"ax","app":"com.apple.finder"}\n{"id":6,"op":"shutdown"}\n')
        follow_replies, _ = decode_replies(follow, "ax-denied")
        denied = follow_replies[0]
        expect(
            denied["ok"] is False and denied.get("code") == "permission",
            "ax must fail closed without permission",
        )
        expect(
            denied.get("error") == "permission: accessibility permission is not granted",
            "ax permission error text",
        )
        expect(set(denied.keys()) == {"id", "ok", "code", "error"}, "ax permission error payload")
        print("PASS ax permission fail-closed")
        return
    candidates = [
        "com.apple.dock",
        "com.apple.finder",
        "com.apple.systemuiserver",
        "com.apple.WindowManager",
    ]
    lines = [
        json.dumps({"id": 10 + offset, "op": "ax", "app": app}).encode() + b"\n"
        for offset, app in enumerate(candidates)
    ]
    lines.append(b'{"id":99,"op":"shutdown"}\n')
    proc = run_helper(binary, b"".join(lines))
    replies, _ = decode_replies(proc, "ax-live")
    validated = False
    for offset, app in enumerate(candidates):
        reply = replies[offset]
        if reply["ok"]:
            validate_ax_payload(reply)
            expect(reply["id"] == 10 + offset, f"ax live {app}: id mismatch")
            validated = True
            break
        expect(
            reply.get("code") in {"not_found", "ambiguous", "permission", "failed"},
            f"ax live {app}: unexpected code {reply.get('code')}",
        )
        expect(set(reply.keys()) == {"id", "ok", "code", "error"}, f"ax live {app}: error payload")
    expect(
        validated,
        "ax live: accessibility available but no system app resolved for a bounded-shape check",
    )
    print("PASS ax permission available bounded-shape")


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



def scenario_native_ops(binary):
    probe = run_helper(binary, b'{"id":1,"op":"ping"}\n{"id":2,"op":"shutdown"}\n')
    probe_replies, _ = decode_replies(probe, "native-probe")
    accessibility = bool(probe_replies[0].get("accessibility"))
    screen_recording = bool(probe_replies[0].get("screenRecording"))
    lines = [
        b'{"id":1,"op":"displays"}\n',
        b'{"id":2,"op":"mirror_status"}\n',
        b'{"id":3,"op":"pid"}\n',
        b'{"id":4,"op":"windows"}\n',
        b'{"id":5,"op":"window","window":4294967295}\n',
        b'{"id":6,"op":"element"}\n',
        b'{"id":7,"op":"act"}\n',
        b'{"id":8,"op":"click"}\n',
        b'{"id":9,"op":"drag"}\n',
        b'{"id":10,"op":"scroll"}\n',
        b'{"id":11,"op":"type"}\n',
        b'{"id":12,"op":"key"}\n',
        b'{"id":13,"op":"typetarget"}\n',
        b'{"id":14,"op":"query"}\n',
        b'{"id":15,"op":"region"}\n',
        b'{"id":16,"op":"shutdown"}\n',
    ]
    proc = run_helper(binary, b"".join(lines))
    replies, _ = decode_replies(proc, "native-ops")
    expect(len(replies) == 16, f"native-ops: expected 16 replies, got {len(replies)}")
    displays, mirror, pid, windows, window, element, act, click, drag, scroll, typ, key, typetarget, query, region = replies[:15]

    expect(displays["ok"] is True, f"displays failed: {displays}")
    expect(isinstance(displays.get("displays"), list), "displays list missing")
    expect(isinstance(displays.get("main_display_id"), int), "main_display_id missing")
    expect("coordinate_space" in displays, "coordinate_space missing")

    expect(mirror["ok"] is True, f"mirror_status failed: {mirror}")
    expect(isinstance(mirror.get("mirror_groups"), list), "mirror_groups missing")
    expect(isinstance(mirror.get("display_ids"), list), "display_ids missing")

    expect(pid["ok"] is True and isinstance(pid.get("pid"), int), f"pid failed: {pid}")
    expect(windows["ok"] is True and isinstance(windows.get("windows"), list), f"windows failed: {windows}")
    expect(window["ok"] is False and window.get("code") == "not_found", f"unknown window expected not_found: {window}")

    for label, reply in [
        ("element", element), ("act", act), ("click", click), ("drag", drag),
        ("scroll", scroll), ("type", typ), ("key", key), ("typetarget", typetarget),
        ("query", query), ("region", region),
    ]:
        expect(reply["ok"] is False and reply.get("code") == "invalid_args", f"{label}: expected invalid_args, got {reply}")
        expect(str(reply.get("error", "")).startswith("invalid_args:"), f"{label}: error prefix missing")
        expect(set(reply.keys()) == {"id", "ok", "code", "error"}, f"{label}: unexpected payload fields")

    missing_app_lines = [
        b'{"id":20,"op":"frame","app":"Goldendive-Smoke-No-Such-App"}\n',
        b'{"id":21,"op":"hash","app":"Goldendive-Smoke-No-Such-App"}\n',
    ]
    proc2 = run_helper(binary, b"".join(missing_app_lines) + b'{"id":22,"op":"shutdown"}\n')
    replies2, _ = decode_replies(proc2, "native-missing-app")
    expected = "not_found" if screen_recording else "permission"
    for index in (0, 1):
        expect(replies2[index]["code"] == expected, f"missing app[{index}] expected {expected}: {replies2[index]}")
    print("PASS native ops metadata/validation/permission shape")

    if not screen_recording:
        proc3 = run_helper(
            binary,
            b'{"id":30,"op":"fullscreen","max_width":64}\n{"id":31,"op":"shutdown"}\n',
        )
        replies3, _ = decode_replies(proc3, "native-capture-denied")
        expect(replies3[0]["code"] == "permission", f"fullscreen must fail closed: {replies3[0]}")
        print("PASS capture permission fail-closed")
        return
    proc3 = run_helper(
        binary,
        b'{"id":30,"op":"fullscreen","max_width":64,"format":"png"}\n{"id":31,"op":"shutdown"}\n',
    )
    replies3, _ = decode_replies(proc3, "native-fullscreen")
    shot = replies3[0]
    expect(shot["ok"] is True, f"fullscreen failed: {shot.get('code')} {shot.get('error')}")
    expect(isinstance(shot.get("display_id"), int), "fullscreen display_id missing")
    expect(isinstance(shot.get("width"), int) and shot["width"] <= 64, "fullscreen width not scaled")
    expect(isinstance(shot.get("png"), str) and shot["png"], "fullscreen png missing")
    print("PASS fullscreen capture max_width scaling")

    if accessibility:
        candidates = ["com.apple.dock", "com.apple.finder", "com.apple.systemuiserver"]
        ty_lines = [
            json.dumps({"id": 40 + offset, "op": "typetarget", "app": app}).encode() + b"\n"
            for offset, app in enumerate(candidates)
        ]
        ty_lines.append(b'{"id":49,"op":"shutdown"}\n')
        proc4 = run_helper(binary, b"".join(ty_lines))
        replies4, _ = decode_replies(proc4, "native-typetarget")
        validated = False
        for offset, app in enumerate(candidates):
            reply = replies4[offset]
            if reply["ok"]:
                for field in ("found", "secure", "focus_secure"):
                    expect(isinstance(reply.get(field), bool), f"typetarget {app}: {field} not bool")
                expect(isinstance(reply.get("fields"), int), f"typetarget {app}: fields not int")
                expect(isinstance(reply.get("focused_role"), str), f"typetarget {app}: focused_role")
                expect("window" in reply, f"typetarget {app}: window missing")
                validated = True
                break
            expect(reply.get("code") in {"not_found", "ambiguous", "permission", "failed"}, f"typetarget {app}: unexpected code {reply.get('code')}")
        expect(validated, "typetarget: no system app resolved for shape check")
        print("PASS typetarget shape")

class SocketLineClient:
    def __init__(self, path, timeout=3.0):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(timeout)
        self.buffer = b""
        try:
            self.sock.connect(path)
        except OSError:
            self.sock.close()
            raise

    def send(self, obj):
        self.send_raw((json.dumps(obj) + "\n").encode("utf-8"))

    def send_raw(self, data):
        self.sock.sendall(data)

    def read(self, timeout=3.0):
        self.sock.settimeout(timeout)
        while b"\n" not in self.buffer:
            chunk = self.sock.recv(4096)
            if not chunk:
                if not self.buffer:
                    return None
                break
            self.buffer += chunk
        if b"\n" in self.buffer:
            line, _, self.buffer = self.buffer.partition(b"\n")
        else:
            line, self.buffer = self.buffer, b""
        return json.loads(line.decode("utf-8"))

    def close(self):
        self.sock.close()


def connect_socket_when_ready(path, proc=None, timeout=4.0):
    deadline = time.time() + timeout
    last_error = None
    while time.time() < deadline:
        if proc is not None and proc.poll() is not None:
            stderr = proc.stderr.read().decode("utf-8", "replace") if proc.stderr else ""
            raise AssertionError(
                f"helper exited early rc={proc.returncode} stderr={stderr!r}"
            )
        try:
            return SocketLineClient(path)
        except OSError as error:
            last_error = error
            time.sleep(0.03)
    raise AssertionError(f"could not connect to socket {path}: {last_error!r}")


def scenario_socket_requires_token(binary):
    sock_dir = tempfile.mkdtemp(prefix="gdsk-noauth-")
    os.chmod(sock_dir, 0o700)
    socket_path = os.path.join(sock_dir, "native.sock")
    env = os.environ.copy()
    env.pop(TOKEN_ENV, None)
    try:
        proc = subprocess.run(
            [str(binary), *HELPER_ARGS, "--socket", socket_path],
            input=b"",
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
            timeout=15,
        )
        expect(proc.returncode == 2, f"no-token socket must exit 2, got {proc.returncode}")
        expect(not os.path.exists(socket_path), "no-token socket must not be created")
        expect(
            b"socket mode requires GOLDENDIVE_HELPER_TOKEN" in proc.stderr,
            "no-token socket stderr must explain the required token",
        )
        print("PASS socket requires auth token")
    finally:
        shutil.rmtree(sock_dir, ignore_errors=True)


def scenario_socket(binary):
    token = "socket-smoke-token-2d7a"
    sock_dir = tempfile.mkdtemp(prefix="gdsk-")
    os.chmod(sock_dir, 0o700)
    socket_path = os.path.join(sock_dir, "native.sock")
    env = os.environ.copy()
    env.pop(TOKEN_ENV, None)
    env[TOKEN_ENV] = token
    procs = []
    try:
        # Pre-create a stale owner-only socket to verify strict stale cleanup.
        stale = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        stale.bind(socket_path)
        stale.close()
        os.chmod(socket_path, 0o600)
        expect(stat.S_ISSOCK(os.lstat(socket_path).st_mode), "stale fixture is not a socket")

        proc = subprocess.Popen(
            [str(binary), *HELPER_ARGS, "--socket", socket_path],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
        )
        procs.append(proc)
        client = connect_socket_when_ready(socket_path, proc)

        st = os.lstat(socket_path)
        expect(stat.S_ISSOCK(st.st_mode), "socket path is not a socket")
        expect((st.st_mode & 0o777) == 0o600, f"socket mode must be 0600, got {oct(st.st_mode & 0o777)}")
        expect(st.st_uid == os.geteuid(), "socket not owned by current uid")
        dir_mode = os.lstat(sock_dir).st_mode & 0o777
        expect(dir_mode == 0o700, f"socket parent mode must be 0700, got {oct(dir_mode)}")

        client.send({"id": 1, "op": "health"})
        reply = client.read()
        expect(reply["id"] == 1 and reply["ok"] is False and reply.get("code") == "auth_failed", f"missing auth: {reply}")
        client.send({"id": 2, "op": "ping", "auth": "wrong-token"})
        reply = client.read()
        expect(reply["id"] == 2 and reply.get("code") == "auth_failed", f"wrong auth: {reply}")
        client.send({"id": 3, "op": "ping", "auth": token})
        reply = client.read()
        expect(
            reply["id"] == 3 and reply["ok"] is True and reply.get("pong") is True and reply.get("auth_required") is True,
            f"authed ping: {reply}",
        )
        client.send({"id": 4, "op": "health", "auth": token})
        reply = client.read()
        expect(reply["id"] == 4 and reply["ok"] is True, f"authed health: {reply}")

        # A second server for the same socket must refuse and leave the first running.
        second = subprocess.run(
            [str(binary), *HELPER_ARGS, "--socket", socket_path],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
            timeout=10,
        )
        expect(second.returncode != 0, "second socket server must fail")
        second_stderr = second.stderr.decode("utf-8", "replace")
        expect("already running" in second_stderr, f"second server diagnostic: {second_stderr!r}")
        client.send({"id": 5, "op": "ping", "auth": token})
        reply = client.read()
        expect(reply["id"] == 5 and reply["ok"] is True, "first server stopped serving")

        # A second concurrent client can exchange requests.
        other = connect_socket_when_ready(socket_path, proc)
        other.send({"id": 6, "op": "ping", "auth": token})
        reply = other.read()
        expect(reply["id"] == 6 and reply["ok"] is True, f"concurrent ping: {reply}")
        other.close()

        client.send({"id": 7, "op": "shutdown", "auth": token})
        reply = client.read()
        expect(reply["id"] == 7 and reply["ok"] is True and reply.get("shutdown") is True, f"shutdown: {reply}")
        expect(client.read(timeout=1.0) is None, "server must close connection after shutdown")
        client.close()
        expect(proc.wait(timeout=5) == 0, f"socket server exit code {proc.returncode}")
        expect(not os.path.exists(socket_path), "socket must be removed on clean shutdown")

        stdout = proc.stdout.read().decode("utf-8", "replace")
        stderr = proc.stderr.read().decode("utf-8", "replace")
        combined = stdout + stderr + second_stderr + second.stdout.decode("utf-8", "replace")
        expect(token not in combined, "socket auth token leaked to stdout/stderr")
        expect("starting socket" in stderr and "auth_required=true" in stderr, "missing socket startup diagnostic")
        expect("socket stopped reason=shutdown" in stderr, "missing shutdown diagnostic")

        # SIGTERM performs the same socket cleanup.
        signal_dir = tempfile.mkdtemp(prefix="gdsg-")
        os.chmod(signal_dir, 0o700)
        signal_client = None
        try:
            signal_path = os.path.join(signal_dir, "native.sock")
            signal_proc = subprocess.Popen(
                [str(binary), *HELPER_ARGS, "--socket", signal_path],
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                env=env,
            )
            procs.append(signal_proc)
            signal_client = connect_socket_when_ready(signal_path, signal_proc)
            signal_client.send({"id": 1, "op": "ping", "auth": token})
            reply = signal_client.read()
            expect(reply["ok"] is True, f"signal server ping: {reply}")
            signal_client.close()
            signal_client = None
            signal_proc.terminate()
            expect(signal_proc.wait(timeout=5) == 0, f"SIGTERM exit code {signal_proc.returncode}")
            expect(not os.path.exists(signal_path), "SIGTERM must remove socket")
        finally:
            if signal_client is not None:
                signal_client.close()
            shutil.rmtree(signal_dir, ignore_errors=True)

        print("PASS socket auth/perms/stale/single-instance/concurrent/shutdown/SIGTERM")
    finally:
        for proc in procs:
            if proc.poll() is None:
                proc.kill()
                proc.wait()
        shutil.rmtree(sock_dir, ignore_errors=True)


def main():
    args = sys.argv[1:]
    helper_mode = False
    socket_only = False
    positional = []
    for arg in args:
        if arg == "--helper":
            helper_mode = True
        elif arg == "--socket-only":
            socket_only = True
        else:
            positional.append(arg)
    global HELPER_ARGS
    HELPER_ARGS = ["--helper"] if helper_mode else []
    binary = Path(positional[0]) if positional else DEFAULT_BINARY
    if not binary.is_file():
        print(f"helper binary not found: {binary} (run `make build` first)", file=sys.stderr)
        return 2
    scenarios = (
        (scenario_socket_requires_token, scenario_socket)
        if socket_only
        else (
            scenario_dev_mode,
            scenario_auth,
            scenario_malformed_and_ops,
            scenario_audio_ops,
            scenario_ax,
            scenario_native_ops,
            scenario_interactive,
            scenario_socket,
        )
    )
    for scenario in scenarios:
        scenario(binary)
    print("ALL SMOKE TESTS PASSED")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except AssertionError as error:
        print(f"SMOKE FAILURE: {error}", file=sys.stderr)
        sys.exit(1)
