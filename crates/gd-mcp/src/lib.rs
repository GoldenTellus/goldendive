//! Unified MCP tool catalog (16 tools) and registry (scope A-04).
#![forbid(unsafe_code)]

pub mod http;
pub mod http_server;
mod http_wire;
pub mod jsonrpc;
pub mod registry;
pub mod server;
pub mod tools;
pub mod transport;

pub use http::{handle_http_request, header_value, HttpResponse};
pub use http_server::{McpHttpServer, DEFAULT_HTTP_TIMEOUT};
pub use registry::{dispatch, ToolError, ToolHandler, ToolResult};
pub use server::{tool_result_json, McpServer};
pub use tools::{tools, ToolSpec, TOOL_NAMES};
pub use transport::{serve_jsonl, MAX_JSONL_LINE_BYTES};
