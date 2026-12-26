//! Unified MCP tool catalog (16 tools), transports and handlers (scope A-04/A-05).
#![forbid(unsafe_code)]

pub mod agent_events;
pub mod browser;
pub mod channel;
pub mod client_tokens;
pub mod client_usage;
pub mod clock;
pub mod control_plane;
pub mod core_tools;
pub mod endpoint;
mod endpoint_auth;
mod endpoint_mcp;
pub mod endpoint_stream;
pub mod handler;
mod handler_scope;
mod handler_tools;
pub mod health;
pub mod helper_backend;
pub mod helper_executor;
pub mod helper_socket;
pub mod http;
mod http_head;
pub mod http_server;
mod http_server_io;
mod http_stream;
mod http_wire;
pub mod jsonrpc;
pub mod live;
pub mod origin;
pub mod plan;
pub mod policy;
pub mod rate_limit;
pub mod registry;
pub mod runtime;
pub mod server;
pub mod session;
pub mod session_stream;
mod session_types;
pub mod sse;
pub mod tools;
pub mod transport;
pub mod validate;
pub mod voice_control;
pub mod voice_models;

pub use browser::{
    handle_browsers_request, is_browser_action, BrowserController, BrowserError, BrowserId,
    BrowserOutcome, BrowserPolicy, BrowserRequest, BrowserSource, BROWSERS_FILE, BROWSERS_PATH,
};
pub use channel::{
    AttachRequest, BackendCall, BackendError, CallRequest, CallResult, ChannelBackend,
    ChannelConfig, ChannelError, ChannelEventKind, ChannelHub, ChannelState, ChannelStatus,
    ChannelSubscription, ChannelTool, ChannelType, DelegateDecider, DelegateError, DelegateOutcome,
    DelegateRun, DelegateState, DelegateVerdict, FollowupUnit, PendingCall, ResidentFollowup,
    ShiftEdit, StdioBackendConfig, StdioJsonlBackend, CHANNEL_ATTACH_PATH, CHANNEL_CALL_PATH,
    CHANNEL_PROTOCOL, CHANNEL_TOOLS_PATH, DEFAULT_IDLE_TIMEOUT, DEFAULT_STDIO_TIMEOUT,
};
pub use client_tokens::{
    app_not_allowed_result, app_scope_for_tool, authenticate_request, client_identity,
    client_label, extract_bearer, hash_secret, http_error_json, is_high_risk_app, normalize_apps,
    validate_app, AppError, AppScope, AuthDecision, AuthFailure, BearerExtract, ClientGrant,
    CreatedToken, PublicToken, RevokedToken, TokenError, TokenStore, TrustAllowlist, TrustStore,
    TrustUpdate, HIGH_RISK_APPS, MAX_APP_CHARS, MAX_TOKENS, MAX_TOKEN_NAME_CHARS, TOKENS_FILE,
    TOKEN_SCOPE_DENIED, TOKEN_SECRET_PREFIX, TRUST_FILE,
};
pub use client_usage::{ClientUsageLog, CLIENT_USAGE_FILE};
pub use control_plane::{
    guides_from_catalog, handle_control_request, is_control_path, is_task_tool_allowed,
    parse_approve_request, parse_stop_request, parse_task_request, providers_from_config,
    AgentTaskRequest, AgentTaskRuntime, AgentTaskStatus, ApproveMode, ApproveRequest, ControlError,
    ControlPlane, PendingApproval, TaskStepRecord, TaskUpdate, AGENT_STOP_PATH,
    AGENT_TASK_APPROVE_PATH, AGENT_TASK_PATH, AGENT_TASK_STOP_PATH, GUIDES_PATH, PROVIDERS_PATH,
    SHUTDOWN_PATH, TASK_ALLOWED_TOOLS, TASK_STEP_RETENTION,
};
pub use core_tools::{
    is_core_action_id, AppleScriptRunner, CommandOutput, CoreBackend, CoreToolsExecutor,
    HandToUserState, RunnerError, RunnerRequest, SystemRunner,
};
pub use endpoint::{
    handle_http_action, handle_http_request_with, HttpAction, HttpState, HttpStream, HEALTH_PATH,
    STATUS_PATH,
};
pub use handler::CoreToolHandler;
pub use health::HealthInfo;
pub use helper_backend::{
    is_helper_op_allowed_for_mcp, HelperBackend, HelperCall, MCP_DENIED_HELPER_OPS,
    MCP_READONLY_HELPER_OPS,
};
pub use helper_executor::HelperExecutor;
pub use helper_socket::{
    SocketHelperCall, DEFAULT_HELPER_TIMEOUT, HELPER_TOKEN_ENV, MAX_HELPER_LINE_BYTES,
};
pub use http::{handle_http_request, header_value, HttpResponse};
pub use http_server::{McpHttpServer, DEFAULT_HTTP_TIMEOUT};
pub use live::{LiveRuntimeBackend, RuntimePolicy, TaskPlanner};
pub use origin::OriginPolicy;
pub use policy::{
    AuthPolicy, AuthPolicyError, BearerToken, HttpPolicy, SessionPolicy, MCP_TOKEN_ENV,
};
pub use rate_limit::{RateLimitConfig, RateLimiter};
pub use registry::{
    dispatch, dispatch_with_identity, CallIdentity, ToolError, ToolHandler, ToolResult,
};
pub use runtime::{ActRequest, ObserveRequest, RuntimeBackend, TaskRequest};
pub use server::{tool_result_json, McpServer};
pub use session::{McpSessionStore, SessionConfig, SessionError, SessionInfo};
pub use session_stream::{SseSubscription, StreamRecv};
pub use sse::SseEvent;
pub use tools::{tools, ToolSpec, TOOL_NAMES};
pub use transport::{serve_jsonl, MAX_JSONL_LINE_BYTES};
