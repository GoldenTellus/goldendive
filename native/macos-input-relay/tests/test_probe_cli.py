#!/usr/bin/env python3
"""Non-TCC smoke tests for macos-input-probe CLI and offline matrix."""
import json
import os
import re
import subprocess
import sys

PROBE = sys.argv[1] if len(sys.argv) > 1 else ".build/macos-input-probe"


def run(args, expect_ok=True):
    p = subprocess.run([PROBE] + args, capture_output=True, text=True, timeout=30)
    if expect_ok and p.returncode != 0:
        raise AssertionError(f"{args} rc={p.returncode}\nstdout={p.stdout}\nstderr={p.stderr}")
    return p


def parse_json(text):
    return json.loads(text.strip())


def test_matrix_offline():
    p = run(["matrix", "--json"])
    data = parse_json(p.stdout)
    assert data["schema"] == "goldendive.input-probe.matrix.v1"
    assert data["mode"] == "offline"
    rows = {r["id"]: r for r in data["rows"]}
    for prefix in ["T1", "T2", "T3", "T4", "T5", "T6", "T7", "T8"]:
        assert any(rid == prefix or rid.startswith(prefix + ".") for rid in rows), prefix
    assert rows["T1"]["offline"]["decision"] == "relay"
    assert rows["T2.fg_keyboard"]["offline"]["decision"] == "pass_normalize"
    assert rows["T2.bg_mouse"]["offline"]["reason"] == "directed_f40_background_mouse"
    assert rows["T2.fg_mouse"]["offline"]["decision"] == "relay"
    assert rows["T3.slps"]["status"] == "classified"
    assert rows["T4.ime"]["offline"]["reason"] == "ime"
    assert rows["T5.hid"]["offline"]["decision"] == "defer"
    assert rows["T5.session"]["offline"]["decision"] == "pass_normalize"
    assert rows["T5.annotated"]["offline"]["decision"] == "pass_untouched"
    assert rows["T6.non_whitelisted"]["offline"]["decision"] == "pass_normalize"
    assert rows["T6.pre_spoofed"]["offline"]["reason"] == "pre_spoofed_no_sender"
    assert rows["T6.fake_f51"]["offline"]["reason"] == "directed_f51"
    assert rows["T6.f42_tunnel_exit"]["offline"]["decision"] == "tunnel_strip"
    assert rows["T7.physical_esc"]["offline"]["decision"] == "physical_takeover"
    assert rows["T7.watchdog_mouse"]["status"] == "pass"
    assert rows["T7.hold_lease_5000"]["status"] == "pass"
    assert rows["T8.tap_retry"]["status"] == "pass"
    assert rows["T8.disabled_revoked_uninstall"]["status"] == "manual_required"
    assert rows["T6.whitelist_self"]["status"] in ("pass", "skipped")
    failed = [r["id"] for r in data["rows"] if r["status"] == "fail"]
    assert not failed, f"failed rows: {failed}"
    # Ensure no raw token-like blob in JSON.
    assert not re.search(r"[0-9a-f]{64}", p.stdout), "64-hex token-like string in matrix output"
    print("[PASS] offline matrix T1-T8 rows")


def test_classify():
    cases = [
        (["--type", "keydown", "--f41", "4242", "--whitelist-ok", "--tap-id", "3"], "relay", "ok"),
        (["--type", "keydown", "--f41", "5555", "--tap-id", "3"], "pass_normalize", "non_whitelisted_sender"),
        (["--type", "mousemove", "--f87", "0", "--f42", "0xabc", "--tap-id", "3"], "pass_normalize", "pre_spoofed_no_sender"),
        (["--type", "keydown", "--f41", "4242", "--f40", "9000", "--whitelist-ok", "--tap-id", "3"], "pass_normalize", "directed_f40_keyboard"),
        (["--type", "keydown", "--f41", "4242", "--whitelist-ok", "--ime", "--tap-id", "3"], "pass_untouched", "ime"),
        (["--type", "sysdef", "--f41", "4242", "--whitelist-ok", "--tap-id", "1"], "defer", "system_defined"),
        (["--type", "sysdef", "--f41", "4242", "--whitelist-ok", "--tap-id", "2"], "pass_normalize", "system_defined"),
        (["--type", "keydown", "--f41", "4242", "--whitelist-ok", "--offline", "--tap-id", "3"], "offline_failopen", "offline"),
        (["--type", "mousemove", "--f41", "4242", "--whitelist-ok", "--f51", "9", "--tap-id", "3"], "pass_normalize", "directed_f51"),
    ]
    for extra, decision, reason in cases:
        p = run(["classify", "--json"] + extra)
        d = parse_json(p.stdout)
        assert d["decision"] == decision, (extra, d)
        assert d["reason"] == reason, (extra, d)
        assert d["exit_invariant_after_normalize"] is True
    print("[PASS] classify CLI")


def test_status_no_token():
    p = run(["status", "--json"], expect_ok=False)
    assert p.returncode in (0, 2), p.returncode
    d = parse_json(p.stdout)
    assert "bridge" in d and "listen_access" in d and "post_access" in d
    assert not re.search(r"[0-9a-fA-F]{64}", p.stdout), "token-like blob leaked in status output"
    print("[PASS] status JSON (no token leak); bridge_ok=%s" % d["bridge"].get("bridge_ok"))


def test_taps_graceful():
    p = run(["taps", "--duration-ms", "20", "--json"], expect_ok=False)
    lines = [ln for ln in p.stdout.splitlines() if ln.strip()]
    assert lines, p.stderr
    summary = None
    for ln in lines:
        obj = json.loads(ln)
        assert obj.get("kind") in ("event", "summary"), obj
        if obj.get("kind") == "summary":
            summary = obj
    assert summary is not None
    if summary.get("ok") is False:
        assert "error" in summary or summary.get("listen_access") == 0
    assert not re.search(r"[0-9a-f]{64}", p.stdout)
    print("[PASS] taps graceful (%s)" % ("created" if summary.get("ok") else "permission-missing"))


def test_inject_safe_paths():
    p = run(["inject", "--path", "ime.note", "--json"], expect_ok=False)
    d = parse_json(p.stdout)
    assert d["ok"] is False and d["status"] == "skipped" and d["path"] == "ime.note"
    p = run(["inject", "--path", "slps.record", "--json"], expect_ok=False)
    d = parse_json(p.stdout)
    assert d["ok"] is False
    print("[PASS] inject safe paths (ime.note skipped, slps unavailable/error)")


if __name__ == "__main__":
    test_matrix_offline()
    test_classify()
    test_status_no_token()
    test_taps_graceful()
    test_inject_safe_paths()
    print("test_probe_cli: PASS")
