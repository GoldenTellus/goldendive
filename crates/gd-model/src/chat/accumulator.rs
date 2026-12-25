use std::collections::BTreeMap;

use super::{ChatResponse, ChatStreamEvent, StopReason, ToolCall, Usage};

#[derive(Debug, Default)]
pub struct ChatAccumulator {
    text: String,
    tool_calls: BTreeMap<usize, ToolCall>,
    usage: Option<Usage>,
    stop_reason: Option<StopReason>,
}

impl ChatAccumulator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn apply(&mut self, event: &ChatStreamEvent) {
        match event {
            ChatStreamEvent::Delta(text) => self.text.push_str(text),
            ChatStreamEvent::ToolCallDelta {
                index,
                id,
                name,
                arguments_delta,
            } => {
                let call = self.tool_calls.entry(*index).or_insert_with(|| ToolCall {
                    id: String::new(),
                    name: String::new(),
                    arguments: String::new(),
                });
                if let Some(id) = id.as_deref().filter(|id| !id.is_empty()) {
                    call.id = id.to_string();
                }
                if let Some(name) = name.as_deref().filter(|name| !name.is_empty()) {
                    call.name = name.to_string();
                }
                call.arguments.push_str(arguments_delta);
            }
            ChatStreamEvent::Usage(usage) => self.usage = Some(*usage),
            ChatStreamEvent::Done(stop) => {
                if stop.is_some() {
                    self.stop_reason = stop.clone();
                }
            }
            ChatStreamEvent::Error(_) => {}
        }
    }

    pub fn finish(self) -> ChatResponse {
        let tool_calls = self
            .tool_calls
            .into_values()
            .enumerate()
            .map(|(idx, mut call)| {
                if call.id.is_empty() {
                    call.id = format!("call_{}", idx + 1);
                }
                call
            })
            .collect();
        ChatResponse {
            text: self.text,
            tool_calls,
            usage: self.usage,
            stop_reason: self.stop_reason,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::ProviderEvent;

    #[test]
    fn accumulator_merges_deltas_tool_calls_usage_and_stop_reason() {
        let mut acc = ChatAccumulator::new();
        acc.apply(&ChatStreamEvent::Delta("hel".into()));
        acc.apply(&ChatStreamEvent::Delta("lo".into()));
        acc.apply(&ChatStreamEvent::ToolCallDelta {
            index: 0,
            id: Some("call_1".into()),
            name: Some("click".into()),
            arguments_delta: "{\"x\":".into(),
        });
        acc.apply(&ChatStreamEvent::ToolCallDelta {
            index: 0,
            id: None,
            name: None,
            arguments_delta: "1}".into(),
        });
        acc.apply(&ChatStreamEvent::Usage(Usage::new(5, 7)));
        acc.apply(&ChatStreamEvent::Done(Some(StopReason::ToolUse)));
        let res = acc.finish();
        assert_eq!(res.text, "hello");
        assert_eq!(
            res.tool_calls,
            vec![ToolCall::new("call_1", "click", "{\"x\":1}")]
        );
        assert_eq!(res.usage, Some(Usage::new(5, 7)));
        assert_eq!(res.stop_reason, Some(StopReason::ToolUse));
    }

    #[test]
    fn missing_tool_ids_are_synthesized_and_provider_events_map() {
        let mut acc = ChatAccumulator::new();
        acc.apply(&ChatStreamEvent::ToolCallDelta {
            index: 2,
            id: None,
            name: Some("look".into()),
            arguments_delta: "{}".into(),
        });
        assert_eq!(acc.finish().tool_calls[0].id, "call_1");

        let ev = ChatStreamEvent::Delta("x".into());
        assert_eq!(
            ev.to_provider_event(),
            Some(ProviderEvent::Delta("x".into()))
        );
        assert_eq!(
            ChatStreamEvent::Done(None).to_provider_event(),
            Some(ProviderEvent::Done)
        );
        assert_eq!(
            ChatStreamEvent::Usage(Usage::new(1, 1)).to_provider_event(),
            None
        );
    }
}
