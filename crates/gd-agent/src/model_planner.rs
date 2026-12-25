//! Provider-backed planner using gd-model's real HTTP/SSE BYOK clients.
//!
//! Model selection and provider configuration come from `gd-config`; API keys are
//! resolved from env or an injected `SecretSource` and never logged or printed.

use std::fmt;

use gd_config::{Config, ProviderConfig};
use gd_model::{
    ChatRequest, ChatStreamEvent, EgressPolicy, Message as ChatMessage, ProviderClient,
    ProviderEndpoint, ProviderKind, ProviderOptions, ReasoningLevel, SecretSource,
    StopReason as ModelStopReason, TransportError, Usage,
};

use crate::events::AgentEvent;
use crate::planner::{
    accumulate_usage, reply_from_chat, AgentPlanner, PlannerContext, PlannerError, PlannerFuture,
};
use crate::thread::{Message, Role};
use crate::tools::{default_system_prompt, tool_definitions, MAX_SYSTEM_PROMPT_CHARS};

#[derive(Debug, Clone, PartialEq)]
pub struct ModelPlannerConfig {
    /// Use streaming (SSE) provider calls when true; otherwise non-streaming JSON.
    pub stream: bool,
    /// Expose structured tool definitions alongside the line DSL.
    pub include_tools: bool,
    /// Optional system prompt override (defaults to the bounded goldendive contract).
    pub system_prompt: Option<String>,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
    pub reasoning: Option<ReasoningLevel>,
    /// Optional model override; defaults to the endpoint/provider model.
    pub model: Option<String>,
}

impl Default for ModelPlannerConfig {
    fn default() -> Self {
        Self {
            stream: true,
            include_tools: true,
            system_prompt: None,
            max_tokens: Some(1024),
            temperature: None,
            reasoning: None,
            model: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannerInitError {
    Config(String),
    Transport(String),
}

impl fmt::Display for PlannerInitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(message) => write!(f, "planner config error: {message}"),
            Self::Transport(message) => write!(f, "planner transport error: {message}"),
        }
    }
}

impl std::error::Error for PlannerInitError {}

impl From<TransportError> for PlannerInitError {
    fn from(error: TransportError) -> Self {
        Self::Transport(error.to_string())
    }
}

/// Infer the provider wire convention for a gd-config provider entry.
pub fn provider_kind_for_config(provider: &ProviderConfig) -> ProviderKind {
    let name = provider.name.to_ascii_lowercase();
    let url = provider.base_url.to_ascii_lowercase();
    if name.contains("anthropic") || url.contains("anthropic.com") {
        ProviderKind::Anthropic
    } else if name.contains("gemini") || url.contains("generativelanguage.googleapis.com") {
        ProviderKind::Gemini
    } else if name.contains("qwen") || name.contains("dashscope") || url.contains("dashscope") {
        ProviderKind::Qwen
    } else if name == "openai" || url.contains("api.openai.com") {
        ProviderKind::OpenAi
    } else {
        ProviderKind::OpenAiCompatible
    }
}

/// Real model-backed planner.
pub struct ModelPlanner {
    client: ProviderClient,
    config: ModelPlannerConfig,
    provider: String,
    usage: Usage,
}

impl fmt::Debug for ModelPlanner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModelPlanner")
            .field("provider", &self.provider)
            .field("endpoint", self.client.endpoint())
            .field("config", &self.config)
            .field("usage", &self.usage)
            .finish()
    }
}

impl ModelPlanner {
    pub fn new(client: ProviderClient, config: ModelPlannerConfig) -> Self {
        let provider = client.endpoint().kind.id().to_string();
        Self {
            client,
            config,
            provider,
            usage: Usage::default(),
        }
    }

    /// Build a planner from a gd-config provider entry using env/SecretSource keys.
    pub fn from_provider_config(
        provider: &ProviderConfig,
        secrets: &dyn SecretSource,
        egress: EgressPolicy,
        options: ProviderOptions,
        planner_config: ModelPlannerConfig,
    ) -> Result<Self, PlannerInitError> {
        let kind = provider_kind_for_config(provider);
        let mut endpoint = ProviderEndpoint::custom(kind, &provider.base_url, &provider.model);
        if let Some(env) = provider.api_key_env.as_deref() {
            if env.trim().is_empty() {
                return Err(PlannerInitError::Config(
                    "provider api_key_env must not be empty".into(),
                ));
            }
            endpoint = endpoint.with_api_key_env(env.trim());
        }
        let mut config = planner_config;
        config.stream = config.stream && provider.stream;
        let client =
            ProviderClient::from_secret_source_with_options(endpoint, egress, secrets, options)?;
        Ok(Self::new(client, config))
    }

    /// Resolve the configured/default provider from `gd-config` and build a planner.
    pub fn from_config(
        cfg: &Config,
        provider_name: Option<&str>,
        secrets: &dyn SecretSource,
        egress: EgressPolicy,
        options: ProviderOptions,
        planner_config: ModelPlannerConfig,
    ) -> Result<Self, PlannerInitError> {
        let name = provider_name
            .or(cfg.provider.as_deref())
            .or_else(|| (cfg.providers.len() == 1).then(|| cfg.providers[0].name.as_str()))
            .ok_or_else(|| PlannerInitError::Config("no provider selected".into()))?;
        let provider = cfg
            .provider(name)
            .ok_or_else(|| PlannerInitError::Config(format!("unknown provider {name}")))?;
        Self::from_provider_config(provider, secrets, egress, options, planner_config)
    }

    pub fn config(&self) -> &ModelPlannerConfig {
        &self.config
    }

    pub fn endpoint(&self) -> &ProviderEndpoint {
        self.client.endpoint()
    }

    /// Cumulative usage across all completed planner turns for this planner instance.
    pub fn usage(&self) -> Usage {
        self.usage
    }

    fn build_request(&self, ctx: &PlannerContext<'_>) -> ChatRequest {
        let mut messages: Vec<ChatMessage> =
            ctx.messages.iter().map(thread_message_to_chat).collect();
        let instruction = ctx.request.instruction.trim();
        if !instruction.is_empty()
            && !messages
                .iter()
                .any(|m| m.role == gd_model::Role::User && m.content.contains(instruction))
        {
            messages.push(ChatMessage::user(ctx.request.instruction));
        }
        let feedback = ctx.request.feedback.trim();
        if !feedback.is_empty() && !feedback_present(ctx.messages, feedback) {
            messages.push(ChatMessage::user(format!("Planner feedback: {feedback}")));
        }
        let system = match &self.config.system_prompt {
            Some(prompt) => cap_chars(prompt, MAX_SYSTEM_PROMPT_CHARS),
            None => default_system_prompt(ctx.width, ctx.height, ctx.mode),
        };
        let mut request = ChatRequest::new(messages).with_system(system);
        if self.config.include_tools {
            request = request.with_tools(tool_definitions());
        }
        if let Some(model) = &self.config.model {
            request = request.with_model(model.clone());
        }
        if let Some(max_tokens) = self.config.max_tokens {
            request = request.with_max_tokens(max_tokens);
        }
        if let Some(temperature) = self.config.temperature {
            request = request.with_temperature(temperature);
        }
        if let Some(reasoning) = self.config.reasoning {
            request = request.with_reasoning(reasoning);
        }
        request
    }

    fn map_error(&self, error: TransportError) -> PlannerError {
        match error {
            TransportError::Cancelled => PlannerError::Cancelled,
            TransportError::Timeout => PlannerError::Timeout,
            TransportError::MissingSecret { env } => {
                PlannerError::Config(format!("missing secret {env}"))
            }
            TransportError::EgressDenied(message) => {
                PlannerError::Config(format!("egress denied: {message}"))
            }
            TransportError::InvalidRequest(message) => PlannerError::Config(message),
            TransportError::InvalidUrl(message) => PlannerError::Config(message),
            other => PlannerError::Provider(other.to_string()),
        }
    }
}

impl AgentPlanner for ModelPlanner {
    fn plan_turn<'a>(&'a mut self, ctx: PlannerContext<'a>) -> PlannerFuture<'a> {
        Box::pin(async move {
            if ctx.cancel.is_cancelled() {
                return Err(PlannerError::Cancelled);
            }
            let request = self.build_request(&ctx);
            let turn = ctx.request.turn;
            let events = ctx.events;
            let response = if self.config.stream {
                let mut saw_error = None;
                let result = self
                    .client
                    .stream_chat(&request, ctx.cancel, |event| match event {
                        ChatStreamEvent::Delta(text) => {
                            events.emit(&AgentEvent::PlannerDelta {
                                turn,
                                text: text.clone(),
                            });
                        }
                        ChatStreamEvent::ToolCallDelta {
                            index,
                            id,
                            name,
                            arguments_delta,
                        } => {
                            events.emit(&AgentEvent::PlannerToolCallDelta {
                                turn,
                                index,
                                id: id.clone(),
                                name: name.clone(),
                                arguments_delta: arguments_delta.clone(),
                            });
                        }
                        ChatStreamEvent::Usage(_) | ChatStreamEvent::Done(_) => {}
                        ChatStreamEvent::Error(message) => {
                            saw_error = Some(message.clone());
                            events.emit(&AgentEvent::PlannerStreamError {
                                turn,
                                message: message.clone(),
                            });
                        }
                    })
                    .await;
                match result {
                    Ok(response) => response,
                    Err(error) => {
                        let mapped = self.map_error(error);
                        if matches!(mapped, PlannerError::Cancelled) {
                            return Err(mapped);
                        }
                        if let Some(message) = saw_error {
                            return Err(PlannerError::Provider(message));
                        }
                        return Err(mapped);
                    }
                }
            } else {
                match self.client.chat_with_cancel(&request, ctx.cancel).await {
                    Ok(response) => response,
                    Err(error) => return Err(self.map_error(error)),
                }
            };
            if let Some(usage) = response.usage {
                self.usage = accumulate_usage(self.usage, usage);
            }
            match &response.stop_reason {
                Some(ModelStopReason::ContentFilter) => {
                    return Err(PlannerError::Refused(
                        "model refused (content_filter)".into(),
                    ));
                }
                Some(ModelStopReason::Other(reason))
                    if reason.to_ascii_lowercase().contains("refus") =>
                {
                    return Err(PlannerError::Refused(reason.clone()));
                }
                _ => {}
            }
            Ok(reply_from_chat(response))
        })
    }
}

fn thread_message_to_chat(message: &Message) -> ChatMessage {
    match message.role {
        Role::System => ChatMessage::system(message.content.clone()),
        Role::User => ChatMessage::user(message.content.clone()),
        Role::Assistant => {
            let mut chat = ChatMessage::assistant(message.content.clone());
            if !message.tool_calls.is_empty() {
                chat = chat.with_tool_calls(message.tool_calls.clone());
            }
            chat
        }
        Role::Tool => ChatMessage::tool(
            message.tool_call_id.clone().unwrap_or_default(),
            message.name.clone().unwrap_or_else(|| "tool".to_string()),
            message.content.clone(),
        ),
    }
}

fn feedback_present(messages: &[Message], feedback: &str) -> bool {
    messages.iter().rev().take(3).any(|message| {
        let content = message.content.trim();
        !content.is_empty() && (feedback.contains(content) || content.contains(feedback))
    })
}

fn cap_chars(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((idx, _)) => text[..idx].to_string(),
        None => text.to_string(),
    }
}
