//! App-side Rust client for goldendive's local VHID bridge.
//!
//! The bridge IPC frames are declared in
//! `native/vhid-bridge/include/goldendive_vhid_proto.h`:
//!
//! * Request: 76 packed little-endian bytes (`magic`, `op`, 3 reserved bytes,
//!   68-byte payload union).
//! * Reply: 32 packed little-endian bytes (`magic`, 8 status flags, `bridge_pid`,
//!   `reports_sent`, `reports_failed`).
//!
//! Every connection must begin with an AUTH frame carrying the 32-byte raw token
//! in `payload.raw[0..31]` and 36 zero bytes in `payload.raw[32..67]`. The token
//! file contains 64 hex characters (optionally followed by a trailing newline)
//! and is validated as an owner-only regular file before use.
//!
//! This module deliberately stays on `std` only (no `libc`, no plist crate) and
//! never logs token material.

use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Wire magic value from `SD_BRIDGE_MAGIC` (`'SDVH'`).
pub const BRIDGE_MAGIC: u32 = 0x5344_5648;
/// Fixed packed request frame size.
pub const REQUEST_LEN: usize = 76;
/// Fixed packed reply frame size.
pub const REPLY_LEN: usize = 32;
/// Payload union size inside a request frame.
pub const PAYLOAD_LEN: usize = 68;
/// Raw token byte length carried by AUTH.
pub const AUTH_TOKEN_BYTES: usize = 32;
/// Zero-filled tail length after the token in the AUTH payload (68 - 32).
pub const AUTH_PAYLOAD_ZERO_BYTES: usize = PAYLOAD_LEN - AUTH_TOKEN_BYTES;
/// Packed `SDKarabinerPointingInput` size.
pub const POINTING_INPUT_LEN: usize = 8;
/// Packed `SDKarabinerKeyboardInput` size.
pub const KEYBOARD_INPUT_LEN: usize = 67;
/// Fixed report id in the keyboard payload.
pub const KEYBOARD_REPORT_ID: u8 = 1;
/// Number of HID usage slots in the keyboard payload.
pub const KEYBOARD_KEY_SLOTS: usize = 32;
/// Bytes before `keys[32]` in the keyboard payload (`report_id`, `modifiers`, `reserved`).
pub const KEYBOARD_HEADER_LEN: usize = 3;

/// `SD_BRIDGE_OP_STATUS`.
pub const OP_STATUS: u8 = 1;
/// `SD_BRIDGE_OP_POINTING`.
pub const OP_POINTING: u8 = 2;
/// `SD_BRIDGE_OP_KEYBOARD`.
pub const OP_KEYBOARD: u8 = 3;
/// `SD_BRIDGE_OP_RESET`.
pub const OP_RESET: u8 = 4;
/// `SD_BRIDGE_OP_AUTH` (must be the first frame on every connection).
pub const OP_AUTH: u8 = 5;

/// Default read/write timeout for bridge sockets.
pub const DEFAULT_BRIDGE_TIMEOUT: Duration = Duration::from_secs(5);

/// Default install manifest written by `scripts/install_vhid.sh`.
pub const DEFAULT_MANIFEST_PATH: &str = "/Library/Preferences/com.goldendive.app.plist";

/// PlistBuddy candidate paths. macOS ships it at `/usr/libexec/PlistBuddy`;
/// `/usr/bin/PlistBuddy` is kept as a fallback for environments that provide it.
pub const PLISTBUDDY_CANDIDATES: [&str; 2] = ["/usr/libexec/PlistBuddy", "/usr/bin/PlistBuddy"];

const MANIFEST_ENDPOINT_KEY: &str = "SDInstallEndpointFile";
const MANIFEST_TOKEN_KEY: &str = "SDInstallTokenFile";
const MAX_MANIFEST_FILE_BYTES: u64 = 256 * 1024;
const MAX_MANIFEST_VALUE_BYTES: usize = 4096;
const MAX_TOKEN_FILE_BYTES: usize = 128;
const MAX_ENDPOINT_FILE_BYTES: usize = 4096;
const MAX_UID_OUTPUT_BYTES: usize = 32;
const UID_PROBE_CANDIDATES: [&str; 2] = ["/usr/bin/id", "/bin/id"];

/// Typed errors returned by the VHID bridge client and discovery helpers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VhidBridgeError {
    /// Filesystem, child-process, or socket I/O failure.
    Io(String),
    /// Malformed, truncated, or unexpected bridge protocol frame.
    Protocol(String),
    /// The bridge rejected AUTH / token verification.
    Auth(String),
    /// The install manifest is missing, a symlink, malformed, or unreadable.
    Manifest(String),
    /// The auth token file failed security or format validation.
    TokenFile(String),
    /// The endpoint file failed security or format validation.
    EndpointFile(String),
    /// A socket read or write timed out.
    Timeout,
}

impl VhidBridgeError {
    /// Stable short error code, mirroring `gd-platform` error conventions.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io(_) => "io",
            Self::Protocol(_) => "protocol",
            Self::Auth(_) => "auth_failed",
            Self::Manifest(_) => "manifest_invalid",
            Self::TokenFile(_) => "token_file_invalid",
            Self::EndpointFile(_) => "endpoint_file_invalid",
            Self::Timeout => "timeout",
        }
    }
}

impl fmt::Display for VhidBridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(msg) => write!(f, "vhid bridge I/O error: {msg}"),
            Self::Protocol(msg) => write!(f, "vhid bridge protocol error: {msg}"),
            Self::Auth(msg) => write!(f, "vhid bridge authentication failed: {msg}"),
            Self::Manifest(msg) => write!(f, "vhid bridge manifest error: {msg}"),
            Self::TokenFile(msg) => write!(f, "vhid bridge token file error: {msg}"),
            Self::EndpointFile(msg) => write!(f, "vhid bridge endpoint file error: {msg}"),
            Self::Timeout => f.write_str("vhid bridge I/O timed out"),
        }
    }
}

impl std::error::Error for VhidBridgeError {}

/// Bridge request opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum BridgeOp {
    Status = 1,
    Pointing = 2,
    Keyboard = 3,
    Reset = 4,
    Auth = 5,
}

impl BridgeOp {
    /// Wire byte for this opcode.
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// Parse a wire opcode byte.
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            OP_STATUS => Some(Self::Status),
            OP_POINTING => Some(Self::Pointing),
            OP_KEYBOARD => Some(Self::Keyboard),
            OP_RESET => Some(Self::Reset),
            OP_AUTH => Some(Self::Auth),
            _ => None,
        }
    }
}

/// Raw 32-byte auth token.
///
/// `Debug` is redacted and `Drop` performs a best-effort zero fill. (No
/// `zeroize` dependency is added; the crate stays std/serde_json only.)
pub struct AuthToken([u8; AUTH_TOKEN_BYTES]);

impl AuthToken {
    /// Wrap raw token bytes.
    pub const fn from_bytes(bytes: [u8; AUTH_TOKEN_BYTES]) -> Self {
        Self(bytes)
    }

    /// Borrow the raw token bytes for frame encoding.
    pub const fn as_bytes(&self) -> &[u8; AUTH_TOKEN_BYTES] {
        &self.0
    }
}

impl fmt::Debug for AuthToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AuthToken([REDACTED])")
    }
}

impl Drop for AuthToken {
    fn drop(&mut self) {
        self.0.fill(0);
        let _ = std::hint::black_box(&self.0);
    }
}

/// Pointing report payload fields (8 packed bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PointingInput {
    /// Bit 0 = left, bit 1 = right, bit 2 = middle.
    pub buttons: u32,
    /// Relative X delta.
    pub x: i8,
    /// Relative Y delta.
    pub y: i8,
    /// Relative vertical wheel delta.
    pub vertical_wheel: i8,
    /// Relative horizontal wheel delta.
    pub horizontal_wheel: i8,
}

impl PointingInput {
    /// Construct a pointing input.
    pub const fn new(buttons: u32, x: i8, y: i8, vertical_wheel: i8, horizontal_wheel: i8) -> Self {
        Self {
            buttons,
            x,
            y,
            vertical_wheel,
            horizontal_wheel,
        }
    }

    /// Encode as the 8-byte packed little-endian `SDKarabinerPointingInput`.
    pub fn to_bytes(&self) -> [u8; POINTING_INPUT_LEN] {
        let mut out = [0u8; POINTING_INPUT_LEN];
        out[0..4].copy_from_slice(&self.buttons.to_le_bytes());
        out[4] = self.x as u8;
        out[5] = self.y as u8;
        out[6] = self.vertical_wheel as u8;
        out[7] = self.horizontal_wheel as u8;
        out
    }

    /// Decode the 8-byte packed little-endian `SDKarabinerPointingInput`.
    pub fn from_bytes(bytes: &[u8; POINTING_INPUT_LEN]) -> Self {
        Self {
            buttons: u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            x: bytes[4] as i8,
            y: bytes[5] as i8,
            vertical_wheel: bytes[6] as i8,
            horizontal_wheel: bytes[7] as i8,
        }
    }
}

/// Keyboard report payload fields.
///
/// The wire frame always carries `report_id = 1` and `reserved = 0`; those
/// invariants are enforced by [`KeyboardInput::to_bytes`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyboardInput {
    /// `SD_HID_MOD_*` modifier bitmask.
    pub modifiers: u8,
    /// 32 USB HID Usage Page 0x07 usage IDs.
    pub keys: [u16; KEYBOARD_KEY_SLOTS],
}

impl KeyboardInput {
    /// Construct a keyboard input.
    pub const fn new(modifiers: u8, keys: [u16; KEYBOARD_KEY_SLOTS]) -> Self {
        Self { modifiers, keys }
    }

    /// Encode as the 67-byte packed little-endian `SDKarabinerKeyboardInput`.
    pub fn to_bytes(&self) -> [u8; KEYBOARD_INPUT_LEN] {
        let mut out = [0u8; KEYBOARD_INPUT_LEN];
        out[0] = KEYBOARD_REPORT_ID;
        out[1] = self.modifiers;
        out[2] = 0;
        for (index, key) in self.keys.iter().enumerate() {
            let offset = KEYBOARD_HEADER_LEN + index * 2;
            out[offset..offset + 2].copy_from_slice(&key.to_le_bytes());
        }
        out
    }

    /// Decode a 67-byte keyboard payload, enforcing `report_id = 1` and
    /// `reserved = 0`.
    pub fn from_wire_bytes(bytes: &[u8; KEYBOARD_INPUT_LEN]) -> Result<Self, VhidBridgeError> {
        if bytes[0] != KEYBOARD_REPORT_ID {
            return Err(VhidBridgeError::Protocol(format!(
                "keyboard report_id must be {KEYBOARD_REPORT_ID}, got {}",
                bytes[0]
            )));
        }
        if bytes[2] != 0 {
            return Err(VhidBridgeError::Protocol(
                "keyboard reserved byte must be 0".into(),
            ));
        }
        let mut keys = [0u16; KEYBOARD_KEY_SLOTS];
        for (index, key) in keys.iter_mut().enumerate() {
            let offset = KEYBOARD_HEADER_LEN + index * 2;
            *key = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
        }
        Ok(Self {
            modifiers: bytes[1],
            keys,
        })
    }
}

/// Decoded 32-byte bridge reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BridgeStatus {
    /// 1 if the request was accepted/sent.
    pub ok: bool,
    /// Connected to Karabiner-VirtualHIDDevice-Daemon.
    pub connected: bool,
    /// DriverKit extension activated.
    pub driver_activated: bool,
    /// Driver connected.
    pub driver_connected: bool,
    /// Driver version mismatch detected.
    pub version_mismatch: bool,
    /// Virtual HID keyboard ready.
    pub kbd_ready: bool,
    /// Virtual HID pointing ready.
    pub pointing_ready: bool,
    /// Reserved reply byte (preserved for completeness).
    pub reserved: u8,
    /// PID of the bridge process.
    pub bridge_pid: i32,
    /// Reports accepted by Karabiner.
    pub reports_sent: u64,
    /// Reports rejected or failed.
    pub reports_failed: u64,
}

/// Decoded request frame fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestFrame {
    /// Request opcode.
    pub op: BridgeOp,
    /// Reserved header bytes (zero on frames produced by this crate).
    pub reserved: [u8; 3],
    /// Raw 68-byte payload union.
    pub payload: [u8; PAYLOAD_LEN],
}

/// Encode a packed 76-byte request frame.
pub fn encode_request_frame(op: BridgeOp, payload: &[u8; PAYLOAD_LEN]) -> [u8; REQUEST_LEN] {
    let mut frame = [0u8; REQUEST_LEN];
    frame[0..4].copy_from_slice(&BRIDGE_MAGIC.to_le_bytes());
    frame[4] = op.as_u8();
    // frame[5..8] reserved stays zero
    frame[8..REQUEST_LEN].copy_from_slice(payload);
    frame
}

/// Decode and validate a packed 76-byte request frame.
pub fn decode_request_frame(frame: &[u8]) -> Result<RequestFrame, VhidBridgeError> {
    if frame.len() != REQUEST_LEN {
        return Err(VhidBridgeError::Protocol(format!(
            "bridge request must be {REQUEST_LEN} bytes, got {}",
            frame.len()
        )));
    }
    let magic = read_u32_le(frame, 0)
        .ok_or_else(|| VhidBridgeError::Protocol("bridge request is missing magic".into()))?;
    if magic != BRIDGE_MAGIC {
        return Err(VhidBridgeError::Protocol(format!(
            "bridge request magic mismatch: 0x{magic:08x}"
        )));
    }
    let op = BridgeOp::from_u8(frame[4]).ok_or_else(|| {
        VhidBridgeError::Protocol(format!("unknown bridge request opcode {}", frame[4]))
    })?;
    let mut reserved = [0u8; 3];
    reserved.copy_from_slice(&frame[5..8]);
    let mut payload = [0u8; PAYLOAD_LEN];
    payload.copy_from_slice(&frame[8..REQUEST_LEN]);
    Ok(RequestFrame {
        op,
        reserved,
        payload,
    })
}

/// Encode an AUTH request: 32-byte token followed by 36 zero bytes.
pub fn encode_auth_request(token: &AuthToken) -> [u8; REQUEST_LEN] {
    let mut payload = [0u8; PAYLOAD_LEN];
    payload[..AUTH_TOKEN_BYTES].copy_from_slice(token.as_bytes());
    encode_request_frame(BridgeOp::Auth, &payload)
}

/// Decode an AUTH payload, enforcing the 32-token + 36-zero-bytes layout.
pub fn decode_auth_payload(payload: &[u8; PAYLOAD_LEN]) -> Result<AuthToken, VhidBridgeError> {
    if payload[AUTH_TOKEN_BYTES..].iter().any(|byte| *byte != 0) {
        return Err(VhidBridgeError::Protocol(format!(
            "AUTH payload must have {AUTH_PAYLOAD_ZERO_BYTES} zero trailing bytes"
        )));
    }
    let mut token = [0u8; AUTH_TOKEN_BYTES];
    token.copy_from_slice(&payload[..AUTH_TOKEN_BYTES]);
    Ok(AuthToken(token))
}

/// Encode a STATUS request (empty payload).
pub fn encode_status_request() -> [u8; REQUEST_LEN] {
    encode_request_frame(BridgeOp::Status, &[0u8; PAYLOAD_LEN])
}

/// Encode a RESET request (empty payload).
pub fn encode_reset_request() -> [u8; REQUEST_LEN] {
    encode_request_frame(BridgeOp::Reset, &[0u8; PAYLOAD_LEN])
}

/// Encode a POINTING request.
pub fn encode_pointing_request(input: &PointingInput) -> [u8; REQUEST_LEN] {
    let mut payload = [0u8; PAYLOAD_LEN];
    payload[..POINTING_INPUT_LEN].copy_from_slice(&input.to_bytes());
    encode_request_frame(BridgeOp::Pointing, &payload)
}

/// Encode a KEYBOARD request.
pub fn encode_keyboard_request(input: &KeyboardInput) -> [u8; REQUEST_LEN] {
    let mut payload = [0u8; PAYLOAD_LEN];
    payload[..KEYBOARD_INPUT_LEN].copy_from_slice(&input.to_bytes());
    encode_request_frame(BridgeOp::Keyboard, &payload)
}

/// Decode and validate a packed 32-byte bridge reply.
pub fn decode_reply(frame: &[u8]) -> Result<BridgeStatus, VhidBridgeError> {
    if frame.len() != REPLY_LEN {
        return Err(VhidBridgeError::Protocol(format!(
            "bridge reply must be {REPLY_LEN} bytes, got {}",
            frame.len()
        )));
    }
    let magic = read_u32_le(frame, 0)
        .ok_or_else(|| VhidBridgeError::Protocol("bridge reply is missing magic".into()))?;
    if magic != BRIDGE_MAGIC {
        return Err(VhidBridgeError::Protocol(format!(
            "bridge reply magic mismatch: 0x{magic:08x}"
        )));
    }
    let bridge_pid = read_i32_le(frame, 12)
        .ok_or_else(|| VhidBridgeError::Protocol("bridge reply is missing bridge_pid".into()))?;
    let reports_sent = read_u64_le(frame, 16)
        .ok_or_else(|| VhidBridgeError::Protocol("bridge reply is missing reports_sent".into()))?;
    let reports_failed = read_u64_le(frame, 24).ok_or_else(|| {
        VhidBridgeError::Protocol("bridge reply is missing reports_failed".into())
    })?;
    Ok(BridgeStatus {
        ok: flag_at(frame, 4),
        connected: flag_at(frame, 5),
        driver_activated: flag_at(frame, 6),
        driver_connected: flag_at(frame, 7),
        version_mismatch: flag_at(frame, 8),
        kbd_ready: flag_at(frame, 9),
        pointing_ready: flag_at(frame, 10),
        reserved: frame[11],
        bridge_pid,
        reports_sent,
        reports_failed,
    })
}

/// Resolved bridge socket and token file paths.
///
/// Use [`VhidBridgePaths::new`] for explicit paths or
/// [`VhidBridgePaths::discover`] / [`VhidBridgePaths::discover_from_manifest`]
/// to resolve them from the installer manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VhidBridgePaths {
    /// Bridge Unix socket path (read from the endpoint file during discovery).
    pub socket_path: PathBuf,
    /// Auth token file path (64 hex chars, mode 0600).
    pub token_path: PathBuf,
}

impl VhidBridgePaths {
    /// Construct paths from explicit socket and token paths.
    pub fn new(socket_path: impl Into<PathBuf>, token_path: impl Into<PathBuf>) -> Self {
        Self {
            socket_path: socket_path.into(),
            token_path: token_path.into(),
        }
    }

    /// Discover paths from the default manifest using the system PlistBuddy.
    pub fn discover() -> Result<Self, VhidBridgeError> {
        Self::discover_from_manifest(Path::new(DEFAULT_MANIFEST_PATH))
    }

    /// Discover paths from `manifest_path` using the system PlistBuddy.
    ///
    /// The manifest is validated as a regular, non-symlink, non-group/other
    /// writable file owned by root or the current user. The endpoint file named
    /// by `SDInstallEndpointFile` is then validated and read to resolve the
    /// socket path. `SDInstallTokenFile` is recorded as `token_path` and is
    /// validated when the token is loaded.
    pub fn discover_from_manifest(manifest_path: &Path) -> Result<Self, VhidBridgeError> {
        let plistbuddy = default_plistbuddy_path()?;
        Self::discover_from_manifest_with_plistbuddy(manifest_path, &plistbuddy)
    }

    /// Discover paths from `manifest_path` using an explicit PlistBuddy binary.
    ///
    /// This is the testable variant of [`VhidBridgePaths::discover_from_manifest`].
    pub fn discover_from_manifest_with_plistbuddy(
        manifest_path: &Path,
        plistbuddy_path: &Path,
    ) -> Result<Self, VhidBridgeError> {
        let current_uid = current_uid()?;
        Self::discover_from_manifest_with_uid(manifest_path, plistbuddy_path, current_uid)
    }

    fn discover_from_manifest_with_uid(
        manifest_path: &Path,
        plistbuddy_path: &Path,
        current_uid: u32,
    ) -> Result<Self, VhidBridgeError> {
        validate_manifest_path(manifest_path, current_uid)?;
        let endpoint_value =
            read_manifest_string(plistbuddy_path, manifest_path, MANIFEST_ENDPOINT_KEY)?;
        let token_value = read_manifest_string(plistbuddy_path, manifest_path, MANIFEST_TOKEN_KEY)?;
        let endpoint_file =
            validate_manifest_absolute_path(MANIFEST_ENDPOINT_KEY, &endpoint_value)?;
        let token_path = validate_manifest_absolute_path(MANIFEST_TOKEN_KEY, &token_value)?;
        let socket_path = read_endpoint_socket_path_with_uid(&endpoint_file, current_uid)?;
        Ok(Self {
            socket_path,
            token_path,
        })
    }

    /// Load and validate the auth token referenced by these paths.
    pub fn load_token(&self) -> Result<AuthToken, VhidBridgeError> {
        load_auth_token(&self.token_path)
    }
}

/// Read and validate the endpoint file, returning the bridge socket path.
///
/// The endpoint file must be a regular, non-symlink, single-link, owner-only
/// (0600-style) file owned by root or the current user. Its content must be a
/// single absolute socket path optionally followed by a trailing newline/CR.
pub fn read_endpoint_socket_path(endpoint_file: &Path) -> Result<PathBuf, VhidBridgeError> {
    let current_uid = current_uid()?;
    read_endpoint_socket_path_with_uid(endpoint_file, current_uid)
}

fn read_endpoint_socket_path_with_uid(
    endpoint_file: &Path,
    current_uid: u32,
) -> Result<PathBuf, VhidBridgeError> {
    let mut file = open_secure_regular_file(endpoint_file, current_uid, "endpoint file", true)
        .map_err(|detail| endpoint_error(endpoint_file, detail))?;
    let metadata = file
        .metadata()
        .map_err(|err| endpoint_error(endpoint_file, format!("cannot stat opened file: {err}")))?;
    if metadata.len() > MAX_ENDPOINT_FILE_BYTES as u64 {
        return Err(endpoint_error(endpoint_file, "file is too large"));
    }
    let mut raw = Vec::new();
    Read::take(&mut file, (MAX_ENDPOINT_FILE_BYTES as u64) + 1)
        .read_to_end(&mut raw)
        .map_err(|err| endpoint_error(endpoint_file, format!("cannot read: {err}")))?;
    if raw.len() > MAX_ENDPOINT_FILE_BYTES {
        return Err(endpoint_error(endpoint_file, "file is too large"));
    }
    let text = std::str::from_utf8(&raw)
        .map_err(|_| endpoint_error(endpoint_file, "content is not valid UTF-8"))?;
    let trimmed = trim_trailing_crlf(text);
    if trimmed.is_empty() {
        return Err(endpoint_error(endpoint_file, "content is empty"));
    }
    if trimmed.bytes().any(|byte| byte < 0x20 || byte == 0x7f) {
        return Err(endpoint_error(
            endpoint_file,
            "content contains control characters",
        ));
    }
    let socket_path = Path::new(trimmed);
    if !socket_path.is_absolute() {
        return Err(endpoint_error(
            endpoint_file,
            "socket path must be absolute",
        ));
    }
    Ok(socket_path.to_path_buf())
}

/// Load and validate the 32-byte auth token from `path`.
///
/// Enforced invariants:
/// * regular file, not a symlink, `nlink == 1`;
/// * no group/other permission bits (mode 0600 / owner-only);
/// * owner is the current uid or root;
/// * exactly 64 hex characters, optionally followed by trailing CR/LF;
/// * bounded read (rejects oversized files).
///
/// The file content is never included in error messages and is zero-filled on
/// drop after decoding.
pub fn load_auth_token(path: &Path) -> Result<AuthToken, VhidBridgeError> {
    let current_uid = current_uid()?;
    load_auth_token_with_uid(path, current_uid)
}

fn load_auth_token_with_uid(path: &Path, current_uid: u32) -> Result<AuthToken, VhidBridgeError> {
    let mut file = open_secure_regular_file(path, current_uid, "token file", true)
        .map_err(|detail| token_error(path, detail))?;
    let metadata = file
        .metadata()
        .map_err(|err| token_error(path, format!("cannot stat opened file: {err}")))?;
    if metadata.len() > MAX_TOKEN_FILE_BYTES as u64 {
        return Err(token_error(path, "file is too large"));
    }

    let mut raw = ZeroizingBuf::<MAX_TOKEN_FILE_BYTES>::new();
    loop {
        if raw.len() == MAX_TOKEN_FILE_BYTES {
            let mut extra = [0u8; 1];
            match file.read(&mut extra) {
                Ok(0) => break,
                Ok(_) => return Err(token_error(path, "file is too large")),
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(err) => return Err(token_error(path, format!("cannot read: {err}"))),
            }
        }
        match file.read(raw.remaining_mut()) {
            Ok(0) => break,
            Ok(n) => raw.advance(n),
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(token_error(path, format!("cannot read: {err}"))),
        }
    }

    let bytes = raw.as_slice();
    let mut hex_len = bytes.len();
    while hex_len > 0 && matches!(bytes[hex_len - 1], b'\n' | b'\r') {
        hex_len -= 1;
    }
    let hex = &bytes[..hex_len];
    if hex.len() != AUTH_TOKEN_BYTES * 2 {
        return Err(token_error(path, "must contain exactly 64 hex characters"));
    }

    let mut decoded = ZeroizingBuf::<AUTH_TOKEN_BYTES>::new();
    for index in 0..AUTH_TOKEN_BYTES {
        let hi = hex_nibble(hex[index * 2]);
        let lo = hex_nibble(hex[index * 2 + 1]);
        match (hi, lo) {
            (Some(hi), Some(lo)) => decoded.bytes[index] = (hi << 4) | lo,
            _ => return Err(token_error(path, "contains non-hex characters")),
        }
    }
    decoded.len = AUTH_TOKEN_BYTES;
    Ok(AuthToken(decoded.bytes))
}

/// Authenticated client for one bridge connection.
///
/// Construction connects to the owner-only Unix socket, installs read/write
/// timeouts, and sends an AUTH frame as the first frame. All request methods
/// exchange one fixed 76-byte request for one fixed 32-byte reply. A reply with
/// `ok = false` is returned as a [`BridgeStatus`] (with counters/readiness) for
/// data operations; only AUTH failure is surfaced as [`VhidBridgeError::Auth`].
#[derive(Debug)]
pub struct VhidBridgeClient {
    stream: UnixStream,
}

impl VhidBridgeClient {
    /// Load the token from `paths.token_path`, connect, and authenticate.
    pub fn connect(paths: &VhidBridgePaths) -> Result<Self, VhidBridgeError> {
        Self::connect_with_timeout(paths, DEFAULT_BRIDGE_TIMEOUT)
    }

    /// Load the token from `paths.token_path`, connect, and authenticate with
    /// an explicit read/write timeout.
    pub fn connect_with_timeout(
        paths: &VhidBridgePaths,
        timeout: Duration,
    ) -> Result<Self, VhidBridgeError> {
        let token = load_auth_token(&paths.token_path)?;
        Self::connect_with_token_and_timeout(&paths.socket_path, &token, timeout)
    }

    /// Connect to `socket_path` and authenticate with an already-loaded token.
    pub fn connect_with_token(
        socket_path: &Path,
        token: &AuthToken,
    ) -> Result<Self, VhidBridgeError> {
        Self::connect_with_token_and_timeout(socket_path, token, DEFAULT_BRIDGE_TIMEOUT)
    }

    /// Connect to `socket_path` and authenticate with an explicit timeout.
    pub fn connect_with_token_and_timeout(
        socket_path: &Path,
        token: &AuthToken,
        timeout: Duration,
    ) -> Result<Self, VhidBridgeError> {
        let stream = connect_stream(socket_path, timeout)?;
        let mut client = Self { stream };
        client.authenticate(token)?;
        Ok(client)
    }

    fn authenticate(&mut self, token: &AuthToken) -> Result<(), VhidBridgeError> {
        let mut frame = encode_auth_request(token);
        let result = self.exchange(&frame);
        frame.fill(0);
        let status = result?;
        if !status.ok {
            return Err(VhidBridgeError::Auth(
                "bridge rejected the authentication token".into(),
            ));
        }
        Ok(())
    }

    /// Query bridge/driver readiness and report counters.
    pub fn status(&mut self) -> Result<BridgeStatus, VhidBridgeError> {
        let frame = encode_status_request();
        self.exchange(&frame)
    }

    /// Send a pointing report.
    pub fn pointing(&mut self, input: PointingInput) -> Result<BridgeStatus, VhidBridgeError> {
        let frame = encode_pointing_request(&input);
        self.exchange(&frame)
    }

    /// Send a keyboard report.
    pub fn keyboard(&mut self, input: KeyboardInput) -> Result<BridgeStatus, VhidBridgeError> {
        let frame = encode_keyboard_request(&input);
        self.exchange(&frame)
    }

    /// Request a keyboard + pointing reset from the bridge.
    pub fn reset(&mut self) -> Result<BridgeStatus, VhidBridgeError> {
        let frame = encode_reset_request();
        self.exchange(&frame)
    }

    fn exchange(&mut self, frame: &[u8; REQUEST_LEN]) -> Result<BridgeStatus, VhidBridgeError> {
        self.stream
            .write_all(frame)
            .map_err(|err| map_io_error("write bridge request", err))?;
        self.stream
            .flush()
            .map_err(|err| map_io_error("flush bridge request", err))?;
        let reply = read_reply_frame(&mut self.stream)?;
        decode_reply(&reply)
    }
}

fn connect_stream(socket_path: &Path, timeout: Duration) -> Result<UnixStream, VhidBridgeError> {
    let meta = fs::symlink_metadata(socket_path).map_err(|err| {
        VhidBridgeError::Io(format!("stat socket {}: {err}", socket_path.display()))
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_socket() {
        return Err(VhidBridgeError::Protocol(format!(
            "bridge path {} is not a real socket",
            socket_path.display()
        )));
    }
    let mode = meta.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(VhidBridgeError::Protocol(format!(
            "bridge socket permissions {mode:o} are not owner-only"
        )));
    }
    let current_uid = current_uid()?;
    let owner = meta.uid();
    if owner != 0 && owner != current_uid {
        return Err(VhidBridgeError::Protocol(format!(
            "bridge socket owner uid {owner} is not root or the current user"
        )));
    }
    let stream = UnixStream::connect(socket_path)
        .map_err(|err| VhidBridgeError::Io(format!("connect {}: {err}", socket_path.display())))?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|err| map_io_error("set bridge read timeout", err))?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|err| map_io_error("set bridge write timeout", err))?;
    Ok(stream)
}

fn read_reply_frame(stream: &mut UnixStream) -> Result<[u8; REPLY_LEN], VhidBridgeError> {
    let mut frame = [0u8; REPLY_LEN];
    let mut filled = 0usize;
    while filled < REPLY_LEN {
        match stream.read(&mut frame[filled..]) {
            Ok(0) => {
                return Err(VhidBridgeError::Protocol(format!(
                    "bridge closed connection after {filled} of {REPLY_LEN} reply bytes"
                )))
            }
            Ok(n) => filled += n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(map_io_error("read bridge reply", err)),
        }
    }
    Ok(frame)
}

fn map_io_error(context: &str, err: std::io::Error) -> VhidBridgeError {
    match err.kind() {
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => VhidBridgeError::Timeout,
        _ => VhidBridgeError::Io(format!("{context}: {err}")),
    }
}

fn token_error(path: &Path, detail: impl fmt::Display) -> VhidBridgeError {
    VhidBridgeError::TokenFile(format!("{}: {detail}", path.display()))
}

fn endpoint_error(path: &Path, detail: impl fmt::Display) -> VhidBridgeError {
    VhidBridgeError::EndpointFile(format!("{}: {detail}", path.display()))
}

fn manifest_error(path: &Path, detail: impl fmt::Display) -> VhidBridgeError {
    VhidBridgeError::Manifest(format!("{}: {detail}", path.display()))
}

fn validate_manifest_path(manifest_path: &Path, current_uid: u32) -> Result<(), VhidBridgeError> {
    if !manifest_path.is_absolute() {
        return Err(VhidBridgeError::Manifest(format!(
            "manifest path {} must be absolute",
            manifest_path.display()
        )));
    }
    let meta = fs::symlink_metadata(manifest_path)
        .map_err(|err| manifest_error(manifest_path, format!("cannot stat manifest: {err}")))?;
    validate_file_metadata(&meta, current_uid, "manifest", false)
        .map_err(|detail| manifest_error(manifest_path, detail))?;
    if meta.len() > MAX_MANIFEST_FILE_BYTES {
        return Err(manifest_error(
            manifest_path,
            format!("manifest is too large ({} bytes)", meta.len()),
        ));
    }
    Ok(())
}

fn read_manifest_string(
    plistbuddy_path: &Path,
    manifest_path: &Path,
    key: &str,
) -> Result<String, VhidBridgeError> {
    let command = format!("Print :{key}");
    let output = Command::new(plistbuddy_path)
        .arg("-c")
        .arg(&command)
        .arg(manifest_path)
        .stdin(Stdio::null())
        .output()
        .map_err(|err| {
            VhidBridgeError::Manifest(format!(
                "cannot run PlistBuddy {}: {err}",
                plistbuddy_path.display()
            ))
        })?;
    if !output.status.success() {
        return Err(manifest_error(
            manifest_path,
            format!("PlistBuddy could not read key {key} ({})", output.status),
        ));
    }
    if output.stdout.len() > MAX_MANIFEST_VALUE_BYTES {
        return Err(manifest_error(
            manifest_path,
            format!("PlistBuddy output for key {key} is too large"),
        ));
    }
    let raw = std::str::from_utf8(&output.stdout)
        .map_err(|_| manifest_error(manifest_path, format!("key {key} is not UTF-8")))?;
    let value = trim_trailing_crlf(raw);
    if value.is_empty() {
        return Err(manifest_error(manifest_path, format!("key {key} is empty")));
    }
    if value.bytes().any(|byte| byte < 0x20 || byte == 0x7f) {
        return Err(manifest_error(
            manifest_path,
            format!("key {key} contains control characters"),
        ));
    }
    Ok(value.to_string())
}

fn validate_manifest_absolute_path(key: &str, value: &str) -> Result<PathBuf, VhidBridgeError> {
    let path = Path::new(value);
    if !path.is_absolute() {
        return Err(VhidBridgeError::Manifest(format!(
            "manifest key {key} must be an absolute path"
        )));
    }
    if path
        .components()
        .any(|component| matches!(component, Component::CurDir | Component::ParentDir))
    {
        return Err(VhidBridgeError::Manifest(format!(
            "manifest key {key} must not contain '.' or '..' components"
        )));
    }
    Ok(path.to_path_buf())
}

fn default_plistbuddy_path() -> Result<PathBuf, VhidBridgeError> {
    for candidate in PLISTBUDDY_CANDIDATES {
        let path = Path::new(candidate);
        if path.is_file() {
            return Ok(path.to_path_buf());
        }
    }
    Err(VhidBridgeError::Manifest(format!(
        "PlistBuddy not found at {}",
        PLISTBUDDY_CANDIDATES.join(" or ")
    )))
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
const O_NOFOLLOW_FLAG: i32 = 0x0100;
#[cfg(target_os = "linux")]
const O_NOFOLLOW_FLAG: i32 = 0o400_000;

fn open_no_follow(path: &Path) -> std::io::Result<File> {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW_FLAG)
            .open(path)
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux")))]
    {
        File::open(path)
    }
}

fn open_secure_regular_file(
    path: &Path,
    current_uid: u32,
    label: &str,
    owner_only: bool,
) -> Result<File, String> {
    let pre = fs::symlink_metadata(path).map_err(|err| format!("cannot stat: {err}"))?;
    validate_file_metadata(&pre, current_uid, label, owner_only)?;
    let file = open_no_follow(path).map_err(|err| format!("cannot open: {err}"))?;
    let post = file
        .metadata()
        .map_err(|err| format!("cannot stat opened file: {err}"))?;
    validate_file_metadata(&post, current_uid, label, owner_only)?;
    if post.dev() != pre.dev() || post.ino() != pre.ino() {
        return Err("file changed while being opened".into());
    }
    Ok(file)
}

fn validate_file_metadata(
    meta: &fs::Metadata,
    current_uid: u32,
    label: &str,
    owner_only: bool,
) -> Result<(), String> {
    if meta.file_type().is_symlink() {
        return Err(format!("{label} must not be a symlink"));
    }
    if !meta.is_file() {
        return Err(format!("{label} must be a regular file"));
    }
    if meta.nlink() != 1 {
        return Err(format!(
            "{label} must have exactly one link (found {})",
            meta.nlink()
        ));
    }
    let mode = meta.permissions().mode() & 0o777;
    if owner_only {
        if mode & 0o077 != 0 {
            return Err(format!(
                "{label} mode {mode:o} must not grant group/other permissions"
            ));
        }
    } else if mode & 0o022 != 0 {
        return Err(format!(
            "{label} mode {mode:o} must not be group/other writable"
        ));
    }
    let owner = meta.uid();
    if owner != 0 && owner != current_uid {
        return Err(format!(
            "{label} owner uid {owner} is not root or the current user"
        ));
    }
    Ok(())
}

fn current_uid() -> Result<u32, VhidBridgeError> {
    let mut failures: Vec<String> = Vec::new();
    for candidate in UID_PROBE_CANDIDATES {
        if !Path::new(candidate).is_file() {
            continue;
        }
        match Command::new(candidate)
            .arg("-u")
            .stdin(Stdio::null())
            .output()
        {
            Ok(output) => match parse_uid_output(&output) {
                Ok(uid) => return Ok(uid),
                Err(detail) => failures.push(format!("{candidate}: {detail}")),
            },
            Err(err) => failures.push(format!("{candidate}: {err}")),
        }
    }
    let detail = if failures.is_empty() {
        "id binary not found".to_string()
    } else {
        failures.join("; ")
    };
    Err(VhidBridgeError::Io(format!(
        "cannot determine current uid: {detail}"
    )))
}

fn parse_uid_output(output: &std::process::Output) -> Result<u32, String> {
    if !output.status.success() {
        return Err(format!("exited with {}", output.status));
    }
    if output.stdout.len() > MAX_UID_OUTPUT_BYTES {
        return Err("output is too large".into());
    }
    let text = std::str::from_utf8(&output.stdout).map_err(|_| "output is not UTF-8")?;
    let trimmed = text.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("output is not a numeric uid".into());
    }
    trimmed
        .parse::<u32>()
        .map_err(|_| "output is not a valid uid".into())
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn trim_trailing_crlf(text: &str) -> &str {
    text.trim_end_matches(['\r', '\n'])
}

fn flag_at(frame: &[u8], offset: usize) -> bool {
    frame.get(offset).is_some_and(|byte| *byte != 0)
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    let array: [u8; 4] = slice.try_into().ok()?;
    Some(u32::from_le_bytes(array))
}

fn read_i32_le(bytes: &[u8], offset: usize) -> Option<i32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    let array: [u8; 4] = slice.try_into().ok()?;
    Some(i32::from_le_bytes(array))
}

fn read_u64_le(bytes: &[u8], offset: usize) -> Option<u64> {
    let end = offset.checked_add(8)?;
    let slice = bytes.get(offset..end)?;
    let array: [u8; 8] = slice.try_into().ok()?;
    Some(u64::from_le_bytes(array))
}

/// Stack buffer that overwrites its contents on drop.
struct ZeroizingBuf<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> ZeroizingBuf<N> {
    fn new() -> Self {
        Self {
            bytes: [0; N],
            len: 0,
        }
    }

    fn len(&self) -> usize {
        self.len
    }

    fn advance(&mut self, count: usize) {
        self.len += count;
    }

    fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.len]
    }

    fn remaining_mut(&mut self) -> &mut [u8] {
        &mut self.bytes[self.len..]
    }
}

impl<const N: usize> Drop for ZeroizingBuf<N> {
    fn drop(&mut self) {
        self.bytes.fill(0);
        let _ = std::hint::black_box(&self.bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicU64, Ordering};

    const TEST_TOKEN_HEX: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

    static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("gd-vhid-unit-{tag}-{}-{id}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn join(&self, name: impl Into<PathBuf>) -> PathBuf {
            self.0.join(name.into())
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_file(path: &Path, content: &[u8], mode: u32) {
        fs::write(path, content).expect("write test file");
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("chmod test file");
    }

    fn write_token_file(path: &Path, content: &str, mode: u32) -> PathBuf {
        write_file(path, content.as_bytes(), mode);
        path.to_path_buf()
    }

    fn write_executable(path: &Path, content: &str) {
        // Write to a sibling temp file then rename so a concurrent Linux test
        // fork cannot inherit a writable fd for the executable and hit ETXTBSY.
        let tmp = path.with_extension("tmp-exec");
        write_file(&tmp, content.as_bytes(), 0o755);
        fs::rename(&tmp, path).expect("rename test executable");
    }

    fn shell_quote(value: &str) -> String {
        format!("'{}'", value.replace('\'', "'\\''"))
    }

    fn fake_plistbuddy(
        dir: &Path,
        manifest_path: &Path,
        endpoint_file: &str,
        token_file: &str,
    ) -> PathBuf {
        let log_path = dir.join("plistbuddy.log");
        let script = format!(
            "#!/bin/sh\n\
             if [ \"$1\" != \"-c\" ] || [ \"$3\" != {manifest} ]; then exit 2; fi\n\
             printf '%s|%s|%s\\n' \"$1\" \"$2\" \"$3\" >> {log}\n\
             case \"$2\" in\n\
               'Print :SDInstallEndpointFile') printf '%s\\n' {endpoint} ;;\n\
               'Print :SDInstallTokenFile') printf '%s\\n' {token} ;;\n\
               *) exit 1 ;;\n\
             esac\n",
            manifest = shell_quote(&manifest_path.to_string_lossy()),
            log = shell_quote(&log_path.to_string_lossy()),
            endpoint = shell_quote(endpoint_file),
            token = shell_quote(token_file),
        );
        let path = dir.join("PlistBuddy");
        write_executable(&path, &script);
        path
    }

    fn sample_manifest() -> &'static str {
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>SDInstallEndpointFile</key>
    <string>/Library/Application Support/00000000-0000-0000-0000-000000000001/.00000000-0000-0000-0000-000000000002</string>
    <key>SDInstallTokenFile</key>
    <string>/Library/Application Support/00000000-0000-0000-0000-000000000001/.00000000-0000-0000-0000-000000000003</string>
</dict>
</plist>
"#
    }

    #[test]
    fn encodes_exact_request_layouts() {
        let token = AuthToken::from_bytes([0xAB; AUTH_TOKEN_BYTES]);
        let auth = encode_auth_request(&token);
        assert_eq!(auth.len(), REQUEST_LEN);
        assert_eq!(&auth[0..4], &[0x48, 0x56, 0x44, 0x53]);
        assert_eq!(auth[4], OP_AUTH);
        assert_eq!(&auth[5..8], &[0, 0, 0]);
        assert_eq!(&auth[8..40], &[0xAB; AUTH_TOKEN_BYTES]);
        assert_eq!(AUTH_PAYLOAD_ZERO_BYTES, 36);
        assert_eq!(auth[40..].len(), 36);
        assert!(auth[40..].iter().all(|byte| *byte == 0));
        let decoded = decode_request_frame(&auth).expect("decode auth request");
        assert_eq!(decoded.op, BridgeOp::Auth);
        assert_eq!(decoded.reserved, [0, 0, 0]);
        assert_eq!(&decoded.payload, &{
            let mut expected = [0u8; PAYLOAD_LEN];
            expected[..AUTH_TOKEN_BYTES].fill(0xAB);
            expected
        });
        let decoded_token = decode_auth_payload(&decoded.payload).expect("decode auth payload");
        assert_eq!(decoded_token.as_bytes(), token.as_bytes());

        let status = encode_status_request();
        assert_eq!(status[4], OP_STATUS);
        assert_eq!(&status[8..], &[0u8; PAYLOAD_LEN]);
        assert_eq!(
            decode_request_frame(&status).expect("status").op,
            BridgeOp::Status
        );

        let reset = encode_reset_request();
        assert_eq!(reset[4], OP_RESET);
        assert_eq!(&reset[8..], &[0u8; PAYLOAD_LEN]);
        assert_eq!(
            decode_request_frame(&reset).expect("reset").op,
            BridgeOp::Reset
        );

        let pointer = PointingInput::new(0x0403_0201, -5, 7, -1, 2);
        assert_eq!(
            pointer.to_bytes(),
            [0x01, 0x02, 0x03, 0x04, 0xfb, 0x07, 0xff, 0x02]
        );
        let pointing = encode_pointing_request(&pointer);
        assert_eq!(pointing[4], OP_POINTING);
        assert_eq!(&pointing[8..16], &pointer.to_bytes());
        assert!(pointing[16..].iter().all(|byte| *byte == 0));
        let decoded = decode_request_frame(&pointing).expect("pointing");
        assert_eq!(decoded.op, BridgeOp::Pointing);
        assert_eq!(
            PointingInput::from_bytes(decoded.payload[..POINTING_INPUT_LEN].try_into().unwrap()),
            pointer
        );

        let mut keys = [0u16; KEYBOARD_KEY_SLOTS];
        keys[0] = 0x0004;
        keys[1] = 0x1234;
        keys[31] = 0xABCD;
        let keyboard_input = KeyboardInput::new(0x05, keys);
        let keyboard_bytes = keyboard_input.to_bytes();
        assert_eq!(keyboard_bytes.len(), KEYBOARD_INPUT_LEN);
        assert_eq!(keyboard_bytes[0], 1);
        assert_eq!(keyboard_bytes[1], 0x05);
        assert_eq!(keyboard_bytes[2], 0);
        assert_eq!(&keyboard_bytes[3..5], &[0x04, 0x00]);
        assert_eq!(&keyboard_bytes[5..7], &[0x34, 0x12]);
        assert_eq!(&keyboard_bytes[65..67], &[0xCD, 0xAB]);
        assert_eq!(
            KeyboardInput::from_wire_bytes(&keyboard_bytes).expect("keyboard decode"),
            keyboard_input
        );
        let keyboard = encode_keyboard_request(&keyboard_input);
        assert_eq!(keyboard.len(), REQUEST_LEN);
        assert_eq!(keyboard[4], OP_KEYBOARD);
        assert_eq!(&keyboard[8..75], &keyboard_bytes);
        assert_eq!(keyboard[75], 0);
        assert!(decode_request_frame(&keyboard).is_ok());
    }

    #[test]
    fn decodes_exact_reply_layout() {
        let spec = TestReply {
            ok: true,
            connected: true,
            driver_activated: false,
            driver_connected: true,
            version_mismatch: false,
            kbd_ready: true,
            pointing_ready: false,
            bridge_pid: -42,
            reports_sent: 0x0102_0304_0506_0708,
            reports_failed: 9,
        };
        let raw = spec.to_bytes();
        assert_eq!(raw.len(), REPLY_LEN);
        assert_eq!(&raw[0..4], &[0x48, 0x56, 0x44, 0x53]);
        assert_eq!(
            decode_reply(&raw).expect("decode reply"),
            BridgeStatus {
                ok: true,
                connected: true,
                driver_activated: false,
                driver_connected: true,
                version_mismatch: false,
                kbd_ready: true,
                pointing_ready: false,
                reserved: 0,
                bridge_pid: -42,
                reports_sent: 0x0102_0304_0506_0708,
                reports_failed: 9,
            }
        );

        let mut bad_magic = raw;
        bad_magic[0..4].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        let err = decode_reply(&bad_magic).unwrap_err();
        assert_eq!(err.code(), "protocol");

        assert!(decode_reply(&raw[..31]).is_err());
        assert!(decode_reply(&[0u8; 33]).is_err());
        assert!(decode_auth_payload(&{
            let mut payload = [0u8; PAYLOAD_LEN];
            payload[AUTH_TOKEN_BYTES] = 1;
            payload
        })
        .is_err());
    }

    #[derive(Clone, Copy)]
    struct TestReply {
        ok: bool,
        connected: bool,
        driver_activated: bool,
        driver_connected: bool,
        version_mismatch: bool,
        kbd_ready: bool,
        pointing_ready: bool,
        bridge_pid: i32,
        reports_sent: u64,
        reports_failed: u64,
    }

    impl TestReply {
        fn to_bytes(self) -> [u8; REPLY_LEN] {
            let mut reply = [0u8; REPLY_LEN];
            reply[0..4].copy_from_slice(&BRIDGE_MAGIC.to_le_bytes());
            reply[4] = u8::from(self.ok);
            reply[5] = u8::from(self.connected);
            reply[6] = u8::from(self.driver_activated);
            reply[7] = u8::from(self.driver_connected);
            reply[8] = u8::from(self.version_mismatch);
            reply[9] = u8::from(self.kbd_ready);
            reply[10] = u8::from(self.pointing_ready);
            reply[12..16].copy_from_slice(&self.bridge_pid.to_le_bytes());
            reply[16..24].copy_from_slice(&self.reports_sent.to_le_bytes());
            reply[24..32].copy_from_slice(&self.reports_failed.to_le_bytes());
            reply
        }
    }

    #[test]
    fn loads_valid_token_formats() {
        let dir = TempDir::new("token-ok");
        let real_uid = current_uid().expect("current uid");
        let cases = [
            format!("{TEST_TOKEN_HEX}\n"),
            TEST_TOKEN_HEX.to_string(),
            format!("{TEST_TOKEN_HEX}\r\n"),
            format!("{}\n", TEST_TOKEN_HEX.to_uppercase()),
        ];
        for (index, content) in cases.iter().enumerate() {
            let path = dir.join(format!("token-{index}"));
            write_token_file(&path, content, 0o600);
            let token = load_auth_token_with_uid(&path, real_uid).expect("valid token");
            assert_eq!(
                token.as_bytes(),
                &[
                    0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc,
                    0xdd, 0xee, 0xff, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99,
                    0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
                ]
            );
            assert_eq!(format!("{token:?}"), "AuthToken([REDACTED])");
        }
    }

    #[test]
    fn rejects_insecure_or_malformed_tokens() {
        let dir = TempDir::new("token-bad");
        let real_uid = current_uid().expect("current uid");

        let loose = dir.join("loose.token");
        write_token_file(&loose, &format!("{TEST_TOKEN_HEX}\n"), 0o644);
        let err = load_auth_token_with_uid(&loose, real_uid).unwrap_err();
        assert_eq!(err.code(), "token_file_invalid");
        assert!(!err.to_string().contains(TEST_TOKEN_HEX));

        let valid = dir.join("valid.token");
        write_token_file(&valid, &format!("{TEST_TOKEN_HEX}\n"), 0o600);
        let link = dir.join("link.token");
        std::os::unix::fs::symlink(&valid, &link).expect("symlink");
        assert_eq!(
            load_auth_token_with_uid(&link, real_uid)
                .unwrap_err()
                .code(),
            "token_file_invalid"
        );

        let hard = dir.join("hard.token");
        fs::hard_link(&valid, &hard).expect("hard link");
        assert_eq!(
            load_auth_token_with_uid(&hard, real_uid)
                .unwrap_err()
                .code(),
            "token_file_invalid"
        );

        let bad_lengths = [
            ("short", format!("{}\n", &TEST_TOKEN_HEX[..62])),
            ("long", format!("{TEST_TOKEN_HEX}00\n")),
            ("empty", String::new()),
            ("two-lines", format!("{TEST_TOKEN_HEX}\n{TEST_TOKEN_HEX}\n")),
        ];
        for (name, content) in bad_lengths {
            let path = dir.join(format!("{name}.token"));
            write_token_file(&path, &content, 0o600);
            let err = load_auth_token_with_uid(&path, real_uid).unwrap_err();
            assert_eq!(err.code(), "token_file_invalid", "case {name}");
        }

        let non_hex = dir.join("nonhex.token");
        write_token_file(&non_hex, &format!("{}zz\n", &TEST_TOKEN_HEX[..62]), 0o600);
        let err = load_auth_token_with_uid(&non_hex, real_uid).unwrap_err();
        assert_eq!(err.code(), "token_file_invalid");

        let secret = dir.join("secret.token");
        write_token_file(&secret, "supersecret-value-not-hex\n", 0o600);
        let err = load_auth_token_with_uid(&secret, real_uid).unwrap_err();
        assert!(!err.to_string().contains("supersecret"));

        let oversized = dir.join("oversized.token");
        write_token_file(&oversized, &"a".repeat(MAX_TOKEN_FILE_BYTES + 1), 0o600);
        assert_eq!(
            load_auth_token_with_uid(&oversized, real_uid)
                .unwrap_err()
                .code(),
            "token_file_invalid"
        );

        if real_uid != 0 {
            assert_eq!(
                load_auth_token_with_uid(&valid, 0).unwrap_err().code(),
                "token_file_invalid"
            );
        }
    }

    #[test]
    fn reads_and_validates_endpoint_file() {
        let dir = TempDir::new("endpoint");
        let endpoint = dir.join("endpoint");
        write_file(&endpoint, b"/tmp/gd-test.sock\n", 0o600);
        let current = current_uid().expect("uid");
        assert_eq!(
            read_endpoint_socket_path_with_uid(&endpoint, current).expect("endpoint"),
            PathBuf::from("/tmp/gd-test.sock")
        );

        write_file(&endpoint, b"/tmp/gd-test.sock\r\n", 0o600);
        assert_eq!(
            read_endpoint_socket_path_with_uid(&endpoint, current).expect("endpoint crlf"),
            PathBuf::from("/tmp/gd-test.sock")
        );

        let bad_contents: [(&str, &[u8]); 5] = [
            ("empty", b""),
            ("relative", b"relative.sock\n"),
            ("multi-line", b"/tmp/a.sock\n/tmp/b.sock\n"),
            ("nul", b"/tmp/a\0.sock\n"),
            ("control", b"/tmp/a\x01.sock\n"),
        ];
        for (name, content) in bad_contents {
            write_file(&endpoint, content, 0o600);
            let err = read_endpoint_socket_path_with_uid(&endpoint, current).unwrap_err();
            assert_eq!(err.code(), "endpoint_file_invalid", "case {name}");
        }

        write_file(&endpoint, b"/tmp/gd-test.sock\n", 0o644);
        assert_eq!(
            read_endpoint_socket_path_with_uid(&endpoint, current)
                .unwrap_err()
                .code(),
            "endpoint_file_invalid"
        );

        write_file(&endpoint, b"/tmp/gd-test.sock\n", 0o600);
        let link = dir.join("endpoint-link");
        std::os::unix::fs::symlink(&endpoint, &link).expect("symlink");
        assert_eq!(
            read_endpoint_socket_path_with_uid(&link, current)
                .unwrap_err()
                .code(),
            "endpoint_file_invalid"
        );

        let oversized = dir.join("endpoint-large");
        write_file(&oversized, &vec![b'a'; MAX_ENDPOINT_FILE_BYTES + 1], 0o600);
        assert_eq!(
            read_endpoint_socket_path_with_uid(&oversized, current)
                .unwrap_err()
                .code(),
            "endpoint_file_invalid"
        );

        if current != 0 {
            assert_eq!(
                read_endpoint_socket_path_with_uid(&endpoint, 0)
                    .unwrap_err()
                    .code(),
                "endpoint_file_invalid"
            );
        }
    }

    #[test]
    fn discovers_paths_from_manifest_via_fake_plistbuddy() {
        let dir = TempDir::new("manifest-ok");
        let current = current_uid().expect("uid");
        let socket_path = dir.join("b.sock");
        let endpoint_file = dir.join("endpoint");
        let token_file = dir.join("token");
        let manifest = dir.join("manifest.plist");
        write_file(
            &endpoint_file,
            format!("{}\n", socket_path.display()).as_bytes(),
            0o600,
        );
        write_token_file(&token_file, &format!("{TEST_TOKEN_HEX}\n"), 0o600);
        write_file(&manifest, sample_manifest().as_bytes(), 0o644);
        let plistbuddy = fake_plistbuddy(
            dir.path(),
            &manifest,
            &endpoint_file.to_string_lossy(),
            &token_file.to_string_lossy(),
        );

        let paths =
            VhidBridgePaths::discover_from_manifest_with_uid(&manifest, &plistbuddy, current)
                .expect("discover paths");
        assert_eq!(paths.socket_path, socket_path);
        assert_eq!(paths.token_path, token_file);

        let log = fs::read_to_string(dir.join("plistbuddy.log")).expect("plistbuddy log");
        let lines: Vec<&str> = log.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("Print :SDInstallEndpointFile"));
        assert!(lines[1].contains("Print :SDInstallTokenFile"));
        let manifest_text = manifest.to_string_lossy();
        assert!(lines[0].ends_with(manifest_text.as_ref()));
    }

    #[test]
    fn manifest_fail_closed_cases() {
        let dir = TempDir::new("manifest-bad");
        let current = current_uid().expect("uid");
        let endpoint_file = dir.join("endpoint");
        let token_file = dir.join("token");
        write_file(&endpoint_file, b"/tmp/gd-test.sock\n", 0o600);
        write_token_file(&token_file, &format!("{TEST_TOKEN_HEX}\n"), 0o600);
        let manifest = dir.join("manifest.plist");
        write_file(&manifest, sample_manifest().as_bytes(), 0o644);
        let plistbuddy = fake_plistbuddy(
            dir.path(),
            &manifest,
            &endpoint_file.to_string_lossy(),
            &token_file.to_string_lossy(),
        );

        let missing = dir.join("missing.plist");
        let err = VhidBridgePaths::discover_from_manifest_with_uid(&missing, &plistbuddy, current)
            .unwrap_err();
        assert_eq!(err.code(), "manifest_invalid");
        assert!(!dir.join("plistbuddy.log").exists());

        let link = dir.join("manifest-link.plist");
        std::os::unix::fs::symlink(&manifest, &link).expect("symlink");
        assert_eq!(
            VhidBridgePaths::discover_from_manifest_with_uid(&link, &plistbuddy, current)
                .unwrap_err()
                .code(),
            "manifest_invalid"
        );

        let loose = dir.join("manifest-loose.plist");
        write_file(&loose, sample_manifest().as_bytes(), 0o666);
        assert_eq!(
            VhidBridgePaths::discover_from_manifest_with_uid(&loose, &plistbuddy, current)
                .unwrap_err()
                .code(),
            "manifest_invalid"
        );

        if current != 0 {
            assert_eq!(
                VhidBridgePaths::discover_from_manifest_with_uid(&manifest, &plistbuddy, 0)
                    .unwrap_err()
                    .code(),
                "manifest_invalid"
            );
        }

        let failing_pb = dir.join("PlistBuddy-fail");
        write_executable(&failing_pb, "#!/bin/sh\nexit 1\n");
        assert_eq!(
            VhidBridgePaths::discover_from_manifest_with_uid(&manifest, &failing_pb, current)
                .unwrap_err()
                .code(),
            "manifest_invalid"
        );

        for (name, output) in [
            ("empty", ""),
            ("relative", "relative/path"),
            ("multi", "/tmp/a\n/tmp/b"),
            ("dotdot", "/tmp/../etc/passwd"),
        ] {
            let pb = dir.join(format!("PlistBuddy-{name}"));
            let script = format!("#!/bin/sh\nprintf '%s\\n' {}\n", shell_quote(output));
            write_executable(&pb, &script);
            let err = VhidBridgePaths::discover_from_manifest_with_uid(&manifest, &pb, current)
                .unwrap_err();
            assert_eq!(err.code(), "manifest_invalid", "case {name}");
        }
    }

    #[test]
    fn current_uid_is_numeric() {
        let uid = current_uid().expect("current uid");
        assert!(uid < u32::MAX);
    }
}
