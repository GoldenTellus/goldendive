#!/usr/bin/env python3
"""Static + CLI safety tests for goldendive's Virtual HID shell scripts."""

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "scripts"
COMMON = SCRIPTS / "lib" / "vhid_common.sh"
PKG_LIB = SCRIPTS / "lib" / "vhid_pkg.sh"

SHA256 = "854caad5ccd5bbcd06614bb7421b2202f328816cc3a14cb0a7fbb80c680fcc24"
TEAM_ID = "G43BCU2T37"


def run(cmd, **kwargs):
    return subprocess.run(cmd, text=True, capture_output=True, timeout=30, **kwargs)


def check(condition, message):
    if not condition:
        raise AssertionError(message)


def test_bash_syntax():
    scripts = sorted(SCRIPTS.rglob("*.sh"))
    check(scripts, "no shell scripts found")
    for path in scripts:
        res = run(["bash", "-n", str(path)])
        check(res.returncode == 0, f"bash -n failed for {path}: {res.stderr}")
    return len(scripts)


def test_pinned_constants():
    common = COMMON.read_text()
    pkg = PKG_LIB.read_text()
    for needle in (
        'VHID_PKG_VER="9.0.0"',
        f'VHID_PKG_SHA256="{SHA256}"',
        f'VHID_KARABINER_TEAM_ID="{TEAM_ID}"',
        'VHID_MANIFEST_PLIST="/Library/Preferences/com.goldendive.app.plist"',
        'VHID_BRIDGE_NAME="GoldendiveHIDBridge"',
        'VHID_PKG_URL="https://github.com/pqrs-org/Karabiner-DriverKit-VirtualHIDDevice/raw/main/dist/${VHID_PKG_NAME}"',
    ):
        check(needle in common, f"missing pinned constant: {needle}")
    for needle in (
        "shasum -a 256",
        "pkgutil --check-signature",
        "signed by a developer certificate issued by Apple for distribution",
        "Developer ID Installer:",
        "--proto '=https'",
        "refusing to install unverified Karabiner driver package",
    ):
        check(needle in pkg, f"missing package verification check: {needle}")


def strip_shell_comments(text):
    return "\n".join(line for line in text.splitlines() if not line.lstrip().startswith("#"))


def strip_c_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return "\n".join(re.sub(r"//.*$", "", line) for line in text.splitlines())


def test_no_skypro_runtime_brand():
    banned = ("skypro", "skydriver", "com.skypro", "com.skydriver")
    targets = [(p, strip_shell_comments) for p in SCRIPTS.rglob("*.sh")]
    bridge = ROOT / "native" / "vhid-bridge"
    targets += [(p, strip_c_comments) for p in bridge.rglob("*.c")]
    targets += [(p, strip_c_comments) for p in bridge.rglob("*.h")]
    for path, stripper in targets:
        runtime = stripper(path.read_text()).lower()
        for word in banned:
            check(word not in runtime, f"runtime brand/path token {word!r} found in {path}")


def test_path_validators():
    uuid = "12345678-1234-5234-8234-123456789abc"  # generic UUID for root path checks
    uuid4 = "12345678-1234-4234-9234-123456789abc"  # strict v4 variant 9 for /tmp sock
    cases = [
        ("is_valid_uuid_plist", f"/Library/LaunchDaemons/com.local.{uuid}.plist", True),
        ("is_valid_uuid_plist", "/Library/LaunchDaemons/com.skypro.hidbridge.plist", False),
        ("is_valid_uuid_plist", f"/Library/LaunchDaemons/com.local.{uuid}.plist/../x", False),
        ("is_valid_uuid_support_dir", f"/Library/Application Support/{uuid}", True),
        ("is_valid_uuid_support_dir", "/Library/Application Support/Goldendive", False),
        ("is_valid_uuid_support_dir", "/Library/Application Support/../etc", False),
        ("is_valid_uuid_log_dir", f"/Library/Logs/{uuid}", True),
        ("is_valid_uuid_log_dir", "/Library/Logs/../x", False),
        ("is_valid_uuid_endpoint_file", f"/Library/Application Support/{uuid}/.{uuid}", True),
        ("is_valid_uuid_endpoint_file", f"/Library/Application Support/{uuid}/endpoint", False),
        ("is_valid_bridge_sock_path", f"/Library/Application Support/{uuid}/b.sock", True),
        ("is_valid_bridge_sock_path", f"/tmp/.{uuid4}.sock", True),
        ("is_valid_bridge_sock_path", f"/tmp/.{uuid}.sock", False),  # version nibble 4 required
        ("is_valid_bridge_sock_path", f"/tmp/.12345678-1234-4234-c234-123456789abc.sock", False),
        ("is_valid_bridge_sock_path", "/tmp/../etc/b.sock", False),
        ("is_valid_bridge_sock_path", "/Library/Application Support/goldendive/b.sock", False),
    ]
    lines = ["set -euo pipefail", f'source "{COMMON}"']
    for fn, value, expected in cases:
        expect_code = 0 if expected else 1
        lines.append(f'if {fn} "{value}"; then rc=0; else rc=1; fi')
        lines.append(f'[[ "$rc" -eq {expect_code} ]] || {{ echo "case failed: {fn} {value} got $rc"; exit 1; }}')
    res = run(["bash", "-c", "\n".join(lines)])
    check(res.returncode == 0, f"validator check failed: {res.stdout}{res.stderr}")


def test_pkg_verification_rejects_bad_file():
    with tempfile.TemporaryDirectory(prefix="gd-vhid-pkg-") as td:
        fake = Path(td) / "Karabiner-DriverKit-VirtualHIDDevice-9.0.0.pkg"
        fake.write_text("not a real signed package\n")
        script = f"""
set -euo pipefail
source "{COMMON}"
source "{PKG_LIB}"
if verify_karabiner_pkg "{fake}"; then echo "unexpectedly accepted"; exit 1; fi
if find_karabiner_pkg_source "{td}" "{td}/missing.pkg" >/dev/null 2>&1; then
  echo "missing local arg unexpectedly resolved"; exit 1
fi
"""
        res = run(["bash", "-c", script])
        check(res.returncode == 0, f"pkg verification guard failed: {res.stdout}{res.stderr}")
        check("SHA-256 mismatch" in res.stderr or "SHA-256 mismatch" in res.stdout,
              "bad package must fail the pinned SHA-256 check")


def test_find_bridge_binary():
    with tempfile.TemporaryDirectory(prefix="gd-vhid-find-") as td:
        tmp = Path(td)
        scripts_dir = tmp / "scripts"
        root = tmp / "root"
        scripts_dir.mkdir()
        (root / "dist" / "local" / "Goldendive.app" / "Contents" / "MacOS").mkdir(parents=True)
        app_bin = root / "dist" / "local" / "Goldendive.app" / "Contents" / "MacOS" / "GoldendiveHIDBridge"
        app_bin.write_text("#!/bin/sh\n")
        app_bin.chmod(0o755)
        # A symlink must never be accepted.
        link = scripts_dir / "GoldendiveHIDBridge"
        link.symlink_to(app_bin)
        script = f"""
set -euo pipefail
source "{COMMON}"
p="$(find_bridge_binary "{scripts_dir}" "{root}")"
printf '%s\\n' "$p"
"""
        env = dict(os.environ, VHID_BRIDGE_INCLUDE_SYSTEM="0")
        res = run(["bash", "-c", script], env=env)
        check(res.returncode == 0 and res.stdout.strip() == str(app_bin),
              f"expected app candidate, got rc={res.returncode} out={res.stdout!r} err={res.stderr!r}")
        # Only a symlink present -> must not resolve.
        app_bin.unlink()
        res = run(["bash", "-c", script], env=env)
        check(res.returncode != 0, "symlinked bridge binary must be rejected")
        # Plain sibling candidate resolves.
        plain = scripts_dir / "GoldendiveHIDBridge"
        link.unlink()
        plain.write_text("#!/bin/sh\n")
        plain.chmod(0o755)
        res = run(["bash", "-c", script], env=env)
        check(res.returncode == 0 and res.stdout.strip() == str(plain),
              f"expected plain candidate, got rc={res.returncode} out={res.stdout!r}")


def test_cli_safety():
    install = SCRIPTS / "install_vhid.sh"
    uninstall = SCRIPTS / "uninstall_vhid.sh"
    build = SCRIPTS / "build_vhid.sh"
    status = SCRIPTS / "vhid_status.sh"
    install_text = install.read_text()
    launchd_text = (SCRIPTS / "lib" / "vhid_launchd.sh").read_text()
    for sh in SCRIPTS.rglob("*.sh"):
        check("tr -d '[:space:]'" not in sh.read_text(),
              f"{sh} must not strip interior spaces from endpoint paths")
    check("SDInstallBridgeLabel" in status.read_text() and "launchctl print" in status.read_text(),
          "vhid_status must detect UUID-named bridge via launchd label")
    common_text = COMMON.read_text()
    check("activate_karabiner_bounded" in install_text and "activate_karabiner_bounded" in common_text,
          "installer must bound extension activation so reboot-needed state cannot hang")
    check("rmdir" in (SCRIPTS / "uninstall_vhid.sh").read_text(),
          "uninstaller must clean empty org.pqrs residual directories")
    for needle in ("TOKEN_FILE", "od -An -N32 -tx1 /dev/urandom", "chmod 600"):
        check(needle in install_text, f"installer missing bridge auth token step: {needle}")
    check("--auth-token-file" in launchd_text, "bridge plist missing --auth-token-file")
    for path, needle in ((install, "Usage:"), (uninstall, "Usage:"), (status, "Usage:")):
        res = run(["bash", str(path), "--help"])
        check(res.returncode == 0 and needle in res.stdout + res.stderr,
              f"{path.name} --help failed: {res.returncode} {res.stderr}")
    res = run(["bash", str(install), "--not-an-option"])
    check(res.returncode != 0 and "unknown option" in res.stderr, "install unknown option must fail")
    res = run(["bash", str(uninstall), "--not-an-option"])
    check(res.returncode != 0 and "unknown option" in res.stderr, "uninstall unknown option must fail")
    res = run(["bash", str(build), "--not-an-option"])
    check(res.returncode != 0 and "unknown argument" in res.stderr, "build unknown option must fail")
    if os.geteuid() != 0:
        for path in (install, uninstall):
            res = run(["bash", str(path)])
            check(res.returncode != 0 and "sudo" in res.stderr,
                  f"{path.name} must refuse non-root without modifying system")
    res = run(["bash", str(status)])
    check(res.returncode == 0 and "RESULT:" in res.stdout,
          f"vhid_status must be read-only and exit 0: {res.returncode} {res.stderr}")


def main():
    checks = [
        ("bash -n syntax", test_bash_syntax),
        ("pinned constants", test_pinned_constants),
        ("no Skypro runtime brand/paths", test_no_skypro_runtime_brand),
        ("UUID/path validators", test_path_validators),
        ("pinned pkg verification", test_pkg_verification_rejects_bad_file),
        ("bridge candidate resolution", test_find_bridge_binary),
        ("script CLI safety", test_cli_safety),
    ]
    for name, fn in checks:
        result = fn()
        detail = f" ({result} scripts)" if result else ""
        print(f"PASS {name}{detail}")
    print("all vhid script tests passed")


if __name__ == "__main__":
    try:
        main()
    except AssertionError as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        sys.exit(1)
