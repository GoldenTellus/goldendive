//! Unified MCP tool catalog (16 tools) and registry (scope A-04).
#![forbid(unsafe_code)]

pub mod registry;
pub mod tools;

pub use registry::{dispatch, ToolError, ToolHandler, ToolResult};
pub use tools::{tools, ToolSpec, TOOL_NAMES};
