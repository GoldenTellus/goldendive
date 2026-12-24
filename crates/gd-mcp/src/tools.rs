use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
    pub read_only: bool,
}

fn schema(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false
    })
}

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

pub fn tools() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "observe",
            description: "Observe an app: accessibility text and optional screenshot/OCR.",
            input_schema: schema(
                json!({"app": {"type": "string"}, "screenshot": {"type": "boolean"}, "ocr": {"type": "boolean"}, "max_width": {"type": "integer"}}),
                &["app"],
            ),
            read_only: true,
        },
        ToolSpec {
            name: "act",
            description: "Run one intent plan of steps with local waiting and a plan-level result.",
            input_schema: schema(
                json!({"app": {"type": "string"}, "steps": {"type": "array", "items": {"type": "object"}}, "until": {"type": "object"}, "timeout_ms": {"type": "number"}, "screenshot": {"type": "boolean"}, "static_layout": {"type": "boolean"}, "state": {"type": "string"}, "max_width": {"type": "integer"}, "capture_id": {"type": "string"}}),
                &["app", "steps"],
            ),
            read_only: false,
        },
        ToolSpec {
            name: "act_together",
            description: "Run 2-5 act plans at the same time, each with its own named cursor.",
            input_schema: schema(
                json!({"plans": {"type": "array", "minItems": 2, "maxItems": 5, "items": {"type": "object"}}}),
                &["plans"],
            ),
            read_only: false,
        },
        ToolSpec {
            name: "point",
            description: "Locate/point at a target in one app (pointer lane).",
            input_schema: schema(json!({"instruction": {"type": "string"}}), &["instruction"]),
            read_only: false,
        },
        ToolSpec {
            name: "run_task",
            description: "Start a natural-language desktop task.",
            input_schema: schema(
                json!({"text": {"type": "string"}, "mode": {"type": "string", "enum": ["dry-run", "background", "drive", "guide"]}, "provider": {"type": "string"}, "decider": {"type": "string"}}),
                &["text"],
            ),
            read_only: false,
        },
        ToolSpec {
            name: "task_status",
            description: "Get one task's state and outcome.",
            input_schema: schema(json!({"id": {"type": "string"}}), &["id"]),
            read_only: true,
        },
        ToolSpec {
            name: "wait_task",
            description: "Wait for a task to finish or timeout.",
            input_schema: schema(
                json!({"id": {"type": "string"}, "timeout_s": {"type": "number"}}),
                &["id"],
            ),
            read_only: true,
        },
        ToolSpec {
            name: "tasks",
            description: "List tasks in this session.",
            input_schema: schema(json!({}), &[]),
            read_only: true,
        },
        ToolSpec {
            name: "stop",
            description: "Stop the current task and cancel pending commands.",
            input_schema: schema(json!({}), &[]),
            read_only: false,
        },
        ToolSpec {
            name: "set_mode",
            description: "Switch mode while idle.",
            input_schema: schema(
                json!({"mode": {"type": "string", "enum": ["dry-run", "background", "drive", "guide"]}}),
                &["mode"],
            ),
            read_only: false,
        },
        ToolSpec {
            name: "status",
            description: "Report mode, readiness, permissions and safety status.",
            input_schema: schema(json!({}), &[]),
            read_only: true,
        },
        ToolSpec {
            name: "decide",
            description: "Answer read-only questions about the screen.",
            input_schema: schema(
                json!({"questions": {"type": "array", "items": {"type": "object"}}}),
                &["questions"],
            ),
            read_only: true,
        },
        ToolSpec {
            name: "list_apps",
            description: "List apps available in the discovery catalog.",
            input_schema: schema(json!({}), &[]),
            read_only: true,
        },
        ToolSpec {
            name: "search_actions",
            description: "Search discovered actions by query.",
            input_schema: schema(json!({"query": {"type": "string"}}), &["query"]),
            read_only: true,
        },
        ToolSpec {
            name: "get_action_guide",
            description: "Read the guide for one discovered action.",
            input_schema: schema(json!({"action_id": {"type": "string"}}), &["action_id"]),
            read_only: true,
        },
        ToolSpec {
            name: "execute_action",
            description: "Run one discovered action (respects safety gates).",
            input_schema: schema(
                json!({"action_id": {"type": "string"}, "input": {"type": "object"}}),
                &["action_id"],
            ),
            read_only: false,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn catalog_has_exactly_sixteen_unique_tools() {
        let specs = tools();
        assert_eq!(specs.len(), 16);
        let mut names = BTreeSet::new();
        for spec in &specs {
            assert!(names.insert(spec.name), "duplicate {}", spec.name);
            assert_eq!(spec.input_schema["type"], "object", "{}", spec.name);
            assert!(
                spec.input_schema.get("properties").is_some(),
                "{}",
                spec.name
            );
        }
        assert_eq!(names.len(), 16);
        for name in TOOL_NAMES {
            assert!(names.contains(name), "missing {name}");
        }
    }
}
