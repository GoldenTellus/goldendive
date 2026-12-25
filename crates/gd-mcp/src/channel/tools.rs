//! Delegate tool catalog exposed by `GET /channel/tools`.
//!
//! The 16 unified MCP tools come from the single catalog in `tools.rs`; only
//! the channel-only `reply` tool is added here (it reports delegate verdict and
//! standby intent).
use serde_json::{json, Value};

use crate::channel::types::CHANNEL_PROTOCOL;
use crate::tools;

pub const REPLY_TOOL: &str = "reply";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelTool {
    pub name: &'static str,
    pub description: &'static str,
    pub read_only: bool,
}

/// The delegate tool list, derived from the unified catalog plus `reply`.
pub fn delegate_tools() -> Vec<ChannelTool> {
    let mut list: Vec<ChannelTool> = tools::tools()
        .into_iter()
        .map(|spec| ChannelTool {
            name: spec.name,
            description: spec.description,
            read_only: spec.read_only,
        })
        .collect();
    list.push(ChannelTool {
        name: REPLY_TOOL,
        description: "Answer the delegated run_id (done only when finished); standby waits for the next message.",
        read_only: true,
    });
    list
}

pub fn is_delegate_tool(name: &str) -> bool {
    name == REPLY_TOOL || tools::TOOL_NAMES.contains(&name)
}

pub fn tools_json() -> Value {
    let tools: Vec<Value> = delegate_tools()
        .into_iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "read_only": tool.read_only,
                "mutating": !tool.read_only,
            })
        })
        .collect();
    json!({
        "protocol": CHANNEL_PROTOCOL,
        "version": CHANNEL_PROTOCOL,
        "tools": tools,
        "count": tools.len(),
    })
}
