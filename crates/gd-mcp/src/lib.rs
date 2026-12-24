//! Unified MCP tool registry (16 tools, scope A-04).
#![forbid(unsafe_code)]

pub const TOOL_NAMES: [&str; 16] = [
    "observe",
    "act",
    "act_together",
    "point",
    "run_task",
    "task_status",
    "wait_task",
    "tasks",
    "stop",
    "set_mode",
    "status",
    "decide",
    "list_apps",
    "search_actions",
    "get_action_guide",
    "execute_action",
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exactly_sixteen_unique_tools() {
        assert_eq!(TOOL_NAMES.len(), 16);
        let mut set = std::collections::BTreeSet::new();
        for name in TOOL_NAMES {
            assert!(set.insert(name), "duplicate {name}");
        }
        assert_eq!(set.len(), 16);
    }
}
