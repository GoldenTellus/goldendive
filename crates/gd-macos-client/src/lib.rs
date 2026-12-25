//! macOS native helper JSONL client (request id matching, auth token, fake transport).
//! Includes the app-side client for goldendive's local VHID bridge.
#![forbid(unsafe_code)]

pub mod client;
pub mod helper_call;
pub mod transport;
#[cfg(unix)]
pub mod vh_bridge;

pub use client::MacosHelperClient;
pub use gd_platform::{HelperReply, PlatformError};
pub use helper_call::{
    helper_auth_token_from_env, HelperJsonlCall, SharedHelperJsonl, HELPER_TOKEN_ENV,
};
pub use transport::HelperTransport;
#[cfg(unix)]
pub use transport::{UnixTransport, DEFAULT_HELPER_TIMEOUT, MAX_HELPER_LINE_BYTES};
#[cfg(unix)]
pub use vh_bridge::{
    decode_auth_payload, decode_reply, decode_request_frame, encode_auth_request,
    encode_keyboard_request, encode_pointing_request, encode_request_frame, encode_reset_request,
    encode_status_request, load_auth_token, read_endpoint_socket_path, AuthToken, BridgeOp,
    BridgeStatus, KeyboardInput, PointingInput, RequestFrame, VhidBridgeClient, VhidBridgeError,
    VhidBridgePaths, AUTH_PAYLOAD_ZERO_BYTES, AUTH_TOKEN_BYTES, BRIDGE_MAGIC,
    DEFAULT_BRIDGE_TIMEOUT, DEFAULT_MANIFEST_PATH, KEYBOARD_HEADER_LEN, KEYBOARD_INPUT_LEN,
    KEYBOARD_KEY_SLOTS, KEYBOARD_REPORT_ID, OP_AUTH, OP_KEYBOARD, OP_POINTING, OP_RESET, OP_STATUS,
    PAYLOAD_LEN, PLISTBUDDY_CANDIDATES, POINTING_INPUT_LEN, REPLY_LEN, REQUEST_LEN,
};
