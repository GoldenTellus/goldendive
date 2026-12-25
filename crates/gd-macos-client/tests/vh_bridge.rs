#![cfg(unix)]

use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use gd_macos_client::vh_bridge::{
    decode_request_frame, BridgeOp, KeyboardInput, PointingInput, RequestFrame, VhidBridgeClient,
    VhidBridgeError, VhidBridgePaths, AUTH_TOKEN_BYTES, KEYBOARD_INPUT_LEN, PAYLOAD_LEN,
    POINTING_INPUT_LEN, REPLY_LEN, REQUEST_LEN,
};

const TEST_TOKEN_HEX: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const SERVER_TIMEOUT: Duration = Duration::from_secs(5);

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("gd-vhid-it-{tag}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn decode_hex_32(hex: &str) -> [u8; AUTH_TOKEN_BYTES] {
    let mut out = [0u8; AUTH_TOKEN_BYTES];
    for (index, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).expect("test hex");
    }
    out
}

fn write_file(path: &Path, content: &[u8], mode: u32) {
    fs::write(path, content).expect("write test file");
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("chmod test file");
}

fn write_token_file(path: &Path) -> PathBuf {
    write_file(path, format!("{TEST_TOKEN_HEX}\n").as_bytes(), 0o600);
    path.to_path_buf()
}

fn write_executable(path: &Path, content: &str) {
    // Write then rename so a concurrent Linux test fork cannot inherit a
    // writable fd for the executable and hit ETXTBSY.
    let tmp = path.with_extension("tmp-exec");
    write_file(&tmp, content.as_bytes(), 0o755);
    fs::rename(&tmp, path).expect("rename test executable");
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn bind_socket(dir: &Path, name: &str, mode: u32) -> (PathBuf, UnixListener) {
    let path = dir.join(name);
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path).expect("bind fake bridge socket");
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).expect("chmod fake socket");
    (path, listener)
}

fn configure_stream(stream: &UnixStream) {
    stream
        .set_read_timeout(Some(SERVER_TIMEOUT))
        .expect("server read timeout");
    stream
        .set_write_timeout(Some(SERVER_TIMEOUT))
        .expect("server write timeout");
}

fn read_request(stream: &mut UnixStream) -> RequestFrame {
    let mut frame = [0u8; REQUEST_LEN];
    stream.read_exact(&mut frame).expect("read request frame");
    decode_request_frame(&frame).expect("decode request frame")
}

#[derive(Clone, Copy)]
struct ReplySpec {
    ok: bool,
    connected: bool,
    driver_activated: bool,
    driver_connected: bool,
    version_mismatch: bool,
    kbd_ready: bool,
    pointing_ready: bool,
    pid: i32,
    sent: u64,
    failed: u64,
}

impl ReplySpec {
    fn base(ok: bool, pid: i32, sent: u64, failed: u64) -> Self {
        Self {
            ok,
            connected: false,
            driver_activated: false,
            driver_connected: false,
            version_mismatch: false,
            kbd_ready: false,
            pointing_ready: false,
            pid,
            sent,
            failed,
        }
    }

    fn to_bytes(self) -> [u8; REPLY_LEN] {
        let mut reply = [0u8; REPLY_LEN];
        reply[0..4].copy_from_slice(&[0x48, 0x56, 0x44, 0x53]);
        reply[4] = u8::from(self.ok);
        reply[5] = u8::from(self.connected);
        reply[6] = u8::from(self.driver_activated);
        reply[7] = u8::from(self.driver_connected);
        reply[8] = u8::from(self.version_mismatch);
        reply[9] = u8::from(self.kbd_ready);
        reply[10] = u8::from(self.pointing_ready);
        reply[11] = 0;
        reply[12..16].copy_from_slice(&self.pid.to_le_bytes());
        reply[16..24].copy_from_slice(&self.sent.to_le_bytes());
        reply[24..32].copy_from_slice(&self.failed.to_le_bytes());
        reply
    }
}

fn write_reply(stream: &mut UnixStream, spec: ReplySpec) {
    stream
        .write_all(&spec.to_bytes())
        .expect("write reply frame");
    stream.flush().expect("flush reply frame");
}

fn read_auth(stream: &mut UnixStream, expected_token: &[u8; AUTH_TOKEN_BYTES]) {
    let req = read_request(stream);
    assert_eq!(req.op, BridgeOp::Auth);
    assert_eq!(req.reserved, [0, 0, 0]);
    assert_eq!(&req.payload[..AUTH_TOKEN_BYTES], expected_token);
    assert_eq!(req.payload[AUTH_TOKEN_BYTES..].len(), 36);
    assert!(req.payload[AUTH_TOKEN_BYTES..]
        .iter()
        .all(|byte| *byte == 0));
}

#[test]
fn auth_first_and_operations_roundtrip() {
    let dir = TempDir::new("ops");
    let (socket_path, listener) = bind_socket(dir.path(), "b.sock", 0o600);
    let token_path = write_token_file(&dir.join("token"));
    let expected_token = decode_hex_32(TEST_TOKEN_HEX);

    let mut keys = [0u16; 32];
    keys[0] = 0x0004;
    keys[1] = 0x001e;
    keys[31] = 0x0035;
    let keyboard_input = KeyboardInput::new(0x02, keys);
    let pointing_input = PointingInput::new(0b101, -12, 34, -3, 5);

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept client");
        configure_stream(&stream);
        let mut ops = Vec::new();

        // AUTH must be the first frame.
        let auth = read_request(&mut stream);
        ops.push(auth.op.as_u8());
        assert_eq!(auth.op, BridgeOp::Auth);
        assert_eq!(auth.reserved, [0, 0, 0]);
        assert_eq!(&auth.payload[..AUTH_TOKEN_BYTES], &expected_token);
        assert!(auth.payload[AUTH_TOKEN_BYTES..]
            .iter()
            .all(|byte| *byte == 0));
        write_reply(&mut stream, ReplySpec::base(true, 4242, 0, 0));

        // STATUS
        let status = read_request(&mut stream);
        ops.push(status.op.as_u8());
        assert_eq!(status.op, BridgeOp::Status);
        assert!(status.payload.iter().all(|byte| *byte == 0));
        let mut status_reply = ReplySpec::base(true, 4242, 7, 3);
        status_reply.connected = true;
        status_reply.driver_activated = true;
        status_reply.driver_connected = true;
        status_reply.kbd_ready = true;
        status_reply.pointing_ready = true;
        write_reply(&mut stream, status_reply);

        // POINTING
        let pointing = read_request(&mut stream);
        ops.push(pointing.op.as_u8());
        assert_eq!(pointing.op, BridgeOp::Pointing);
        assert_eq!(
            &pointing.payload[..4],
            &pointing_input.buttons.to_le_bytes()
        );
        assert_eq!(pointing.payload[4], -12i8 as u8);
        assert_eq!(pointing.payload[5], 34i8 as u8);
        assert_eq!(pointing.payload[6], -3i8 as u8);
        assert_eq!(pointing.payload[7], 5i8 as u8);
        assert!(pointing.payload[POINTING_INPUT_LEN..]
            .iter()
            .all(|byte| *byte == 0));
        write_reply(&mut stream, ReplySpec::base(false, 4242, 7, 4));

        // KEYBOARD
        let keyboard = read_request(&mut stream);
        ops.push(keyboard.op.as_u8());
        assert_eq!(keyboard.op, BridgeOp::Keyboard);
        assert_eq!(keyboard.payload[0], 1);
        assert_eq!(keyboard.payload[1], 0x02);
        assert_eq!(keyboard.payload[2], 0);
        assert_eq!(&keyboard.payload[3..5], &[0x04, 0x00]);
        assert_eq!(&keyboard.payload[5..7], &[0x1e, 0x00]);
        assert_eq!(&keyboard.payload[65..67], &[0x35, 0x00]);
        assert_eq!(keyboard.payload[67], 0);
        assert_eq!(keyboard.payload[KEYBOARD_INPUT_LEN], 0);
        write_reply(&mut stream, ReplySpec::base(true, 4242, 8, 4));

        // RESET
        let reset = read_request(&mut stream);
        ops.push(reset.op.as_u8());
        assert_eq!(reset.op, BridgeOp::Reset);
        assert!(reset.payload.iter().all(|byte| *byte == 0));
        write_reply(&mut stream, ReplySpec::base(true, 4242, 8, 4));

        ops
    });

    let paths = VhidBridgePaths::new(&socket_path, &token_path);
    let mut client = VhidBridgeClient::connect_with_timeout(&paths, SERVER_TIMEOUT)
        .expect("connect and authenticate");

    let status = client.status().expect("status");
    assert!(status.ok);
    assert!(status.connected);
    assert!(status.driver_activated);
    assert!(status.driver_connected);
    assert!(!status.version_mismatch);
    assert!(status.kbd_ready);
    assert!(status.pointing_ready);
    assert_eq!(status.bridge_pid, 4242);
    assert_eq!(status.reports_sent, 7);
    assert_eq!(status.reports_failed, 3);

    let pointing = client.pointing(pointing_input).expect("pointing");
    assert!(!pointing.ok);
    assert_eq!(pointing.reports_sent, 7);
    assert_eq!(pointing.reports_failed, 4);

    let keyboard = client.keyboard(keyboard_input).expect("keyboard");
    assert!(keyboard.ok);
    assert_eq!(keyboard.reports_sent, 8);
    assert_eq!(keyboard.reports_failed, 4);

    let reset = client.reset().expect("reset");
    assert!(reset.ok);
    assert_eq!(reset.reports_sent, 8);
    assert_eq!(reset.reports_failed, 4);

    drop(client);
    let ops = server.join().expect("fake bridge thread");
    assert_eq!(
        ops,
        vec![
            BridgeOp::Auth.as_u8(),
            BridgeOp::Status.as_u8(),
            BridgeOp::Pointing.as_u8(),
            BridgeOp::Keyboard.as_u8(),
            BridgeOp::Reset.as_u8(),
        ]
    );
}

#[test]
fn wrong_token_is_rejected_by_bridge() {
    let dir = TempDir::new("wrong-token");
    let (socket_path, listener) = bind_socket(dir.path(), "b.sock", 0o600);
    let wrong_hex = "ff".repeat(32);
    let token_path = dir.join("token");
    write_file(&token_path, format!("{wrong_hex}\n").as_bytes(), 0o600);
    let expected_wrong = decode_hex_32(&wrong_hex);

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept client");
        configure_stream(&stream);
        read_auth(&mut stream, &expected_wrong);
        write_reply(&mut stream, ReplySpec::base(false, 123, 0, 0));
    });

    let paths = VhidBridgePaths::new(&socket_path, &token_path);
    let err = match VhidBridgeClient::connect_with_timeout(&paths, SERVER_TIMEOUT) {
        Ok(_) => panic!("wrong token was accepted"),
        Err(err) => err,
    };
    assert!(matches!(err, VhidBridgeError::Auth(_)));
    assert_eq!(err.code(), "auth_failed");
    server.join().expect("fake bridge thread");
}

#[test]
fn rejects_reply_with_bad_magic() {
    let dir = TempDir::new("bad-magic");
    let (socket_path, listener) = bind_socket(dir.path(), "b.sock", 0o600);
    let token_path = write_token_file(&dir.join("token"));
    let expected_token = decode_hex_32(TEST_TOKEN_HEX);

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept client");
        configure_stream(&stream);
        read_auth(&mut stream, &expected_token);
        write_reply(&mut stream, ReplySpec::base(true, 55, 0, 0));
        let req = read_request(&mut stream);
        assert_eq!(req.op, BridgeOp::Status);
        let mut reply = ReplySpec::base(true, 55, 0, 0).to_bytes();
        reply[0..4].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        stream.write_all(&reply).expect("write bad-magic reply");
    });

    let paths = VhidBridgePaths::new(&socket_path, &token_path);
    let mut client =
        VhidBridgeClient::connect_with_timeout(&paths, SERVER_TIMEOUT).expect("connect");
    let err = match client.status() {
        Ok(_) => panic!("bad magic reply was accepted"),
        Err(err) => err,
    };
    assert!(matches!(err, VhidBridgeError::Protocol(_)));
    assert_eq!(err.code(), "protocol");
    drop(client);
    server.join().expect("fake bridge thread");
}

#[test]
fn rejects_truncated_reply() {
    let dir = TempDir::new("short-reply");
    let (socket_path, listener) = bind_socket(dir.path(), "b.sock", 0o600);
    let token_path = write_token_file(&dir.join("token"));
    let expected_token = decode_hex_32(TEST_TOKEN_HEX);

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept client");
        configure_stream(&stream);
        read_auth(&mut stream, &expected_token);
        write_reply(&mut stream, ReplySpec::base(true, 56, 0, 0));
        let req = read_request(&mut stream);
        assert_eq!(req.op, BridgeOp::Status);
        stream.write_all(&[0u8; 16]).expect("write partial reply");
    });

    let paths = VhidBridgePaths::new(&socket_path, &token_path);
    let mut client =
        VhidBridgeClient::connect_with_timeout(&paths, SERVER_TIMEOUT).expect("connect");
    let err = match client.status() {
        Ok(_) => panic!("truncated reply was accepted"),
        Err(err) => err,
    };
    assert!(matches!(err, VhidBridgeError::Protocol(_)));
    assert_eq!(err.code(), "protocol");
    drop(client);
    server.join().expect("fake bridge thread");
}

#[test]
fn socket_timeout_maps_to_timeout_error() {
    let dir = TempDir::new("timeout");
    let (socket_path, listener) = bind_socket(dir.path(), "b.sock", 0o600);
    let token_path = write_token_file(&dir.join("token"));
    let expected_token = decode_hex_32(TEST_TOKEN_HEX);

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept client");
        configure_stream(&stream);
        read_auth(&mut stream, &expected_token);
        write_reply(&mut stream, ReplySpec::base(true, 57, 0, 0));
        let req = read_request(&mut stream);
        assert_eq!(req.op, BridgeOp::Status);
        thread::sleep(Duration::from_millis(600));
    });

    let paths = VhidBridgePaths::new(&socket_path, &token_path);
    let mut client = VhidBridgeClient::connect_with_timeout(&paths, Duration::from_millis(250))
        .expect("connect");
    let err = match client.status() {
        Ok(_) => panic!("timed-out request succeeded"),
        Err(err) => err,
    };
    assert_eq!(err, VhidBridgeError::Timeout);
    assert_eq!(err.code(), "timeout");
    drop(client);
    server.join().expect("fake bridge thread");
}

#[test]
fn rejects_insecure_or_symlinked_socket_paths() {
    let dir = TempDir::new("socket-security");
    let token_path = write_token_file(&dir.join("token"));

    let (loose_socket, _loose_listener) = bind_socket(dir.path(), "loose.sock", 0o666);
    let paths = VhidBridgePaths::new(&loose_socket, &token_path);
    let err = match VhidBridgeClient::connect_with_timeout(&paths, SERVER_TIMEOUT) {
        Ok(_) => panic!("loose socket permissions accepted"),
        Err(err) => err,
    };
    assert!(matches!(err, VhidBridgeError::Protocol(_)));

    let (real_socket, _real_listener) = bind_socket(dir.path(), "real.sock", 0o600);
    let link = dir.join("link.sock");
    std::os::unix::fs::symlink(&real_socket, &link).expect("symlink socket");
    let paths = VhidBridgePaths::new(&link, &token_path);
    let err = match VhidBridgeClient::connect_with_timeout(&paths, SERVER_TIMEOUT) {
        Ok(_) => panic!("symlink socket accepted"),
        Err(err) => err,
    };
    assert!(matches!(err, VhidBridgeError::Protocol(_)));
}

#[test]
fn discovers_paths_from_manifest_and_connects() {
    let dir = TempDir::new("discover");
    let (socket_path, listener) = bind_socket(dir.path(), "b.sock", 0o600);
    let token_path = write_token_file(&dir.join("token"));
    let endpoint_file = dir.join("endpoint");
    write_file(
        &endpoint_file,
        format!("{}\n", socket_path.display()).as_bytes(),
        0o600,
    );
    let manifest = dir.join("manifest.plist");
    write_file(
        &manifest,
        br#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0">
<dict>
    <key>SDInstallEndpointFile</key>
    <string>/Library/Application Support/00000000-0000-0000-0000-000000000001/.00000000-0000-0000-0000-000000000002</string>
    <key>SDInstallTokenFile</key>
    <string>/Library/Application Support/00000000-0000-0000-0000-000000000001/.00000000-0000-0000-0000-000000000003</string>
</dict>
</plist>
"#,
        0o644,
    );
    let plistbuddy = dir.join("PlistBuddy");
    let script = format!(
        "#!/bin/sh\n\
         case \"$2\" in\n\
           'Print :SDInstallEndpointFile') printf '%s\\n' {} ;;\n\
           'Print :SDInstallTokenFile') printf '%s\\n' {} ;;\n\
           *) exit 1 ;;\n\
         esac\n",
        shell_quote(&endpoint_file.to_string_lossy()),
        shell_quote(&token_path.to_string_lossy()),
    );
    write_executable(&plistbuddy, &script);

    let expected_token = decode_hex_32(TEST_TOKEN_HEX);
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept client");
        configure_stream(&stream);
        read_auth(&mut stream, &expected_token);
        write_reply(&mut stream, ReplySpec::base(true, 99, 0, 0));
        let req = read_request(&mut stream);
        assert_eq!(req.op, BridgeOp::Status);
        let mut reply = ReplySpec::base(true, 99, 11, 2);
        reply.connected = true;
        write_reply(&mut stream, reply);
    });

    let paths = VhidBridgePaths::discover_from_manifest_with_plistbuddy(&manifest, &plistbuddy)
        .expect("discover paths from manifest");
    assert_eq!(paths.socket_path, socket_path);
    assert_eq!(paths.token_path, token_path);
    let token = paths.load_token().expect("load discovered token");
    assert_eq!(token.as_bytes(), &expected_token);
    drop(token);

    let mut client =
        VhidBridgeClient::connect_with_timeout(&paths, SERVER_TIMEOUT).expect("connect");
    let status = client.status().expect("status");
    assert!(status.ok);
    assert!(status.connected);
    assert_eq!(status.bridge_pid, 99);
    assert_eq!(status.reports_sent, 11);
    assert_eq!(status.reports_failed, 2);
    drop(client);
    server.join().expect("fake bridge thread");
}

// Keep layout constants referenced in assertions above.
#[test]
fn frame_size_constants_match_protocol() {
    assert_eq!(REQUEST_LEN, 76);
    assert_eq!(REPLY_LEN, 32);
    assert_eq!(PAYLOAD_LEN, 68);
    assert_eq!(AUTH_TOKEN_BYTES, 32);
    assert_eq!(POINTING_INPUT_LEN, 8);
    assert_eq!(KEYBOARD_INPUT_LEN, 67);
    assert_eq!(KEYBOARD_INPUT_LEN + 1, PAYLOAD_LEN);
}
