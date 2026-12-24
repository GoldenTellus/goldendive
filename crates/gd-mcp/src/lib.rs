//! Unified MCP tool catalog (16 tools) and registry (scope A-04).
#![forbid(unsafe_code)]

pub mod jsonrpc;
pub mod registry;
pub mod server;
pub mod tools;

pub use registry::{dispatch, ToolError, ToolHandler, ToolResult};
pub use server::{tool_result_json, McpServer};
pub use tools::{tools, ToolSpec, TOOL_NAMES};
