use std::fmt;

use serde_json::Value;

use crate::cancel::CancelToken;
use crate::chat::{ChatAccumulator, ChatRequest, ChatResponse, ChatStreamEvent};
use crate::egress::EgressPolicy;
use crate::secret::{redact_text, EnvSecrets, SecretSource, SecretString};
use crate::transport::{HttpProviderClient, TransportError};

use super::client_util::{resolve_secret, sanitize_error};
use super::decoder::Decoder;
use super::endpoint::{ProviderEndpoint, ProviderKind, ProviderOptions};
use super::util::PreparedRequest;
use super::{anthropic, gemini, openai};

pub struct ProviderClient {
    endpoint: ProviderEndpoint,
    transport: HttpProviderClient,
    secret: SecretString,
}

impl fmt::Debug for ProviderClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProviderClient")
            .field("endpoint", &self.endpoint)
            .field("transport", &self.transport)
            .field("secret", &self.secret)
            .finish()
    }
}

impl ProviderClient {
    pub fn new(
        endpoint: ProviderEndpoint,
        egress: EgressPolicy,
        secret: SecretString,
        options: ProviderOptions,
    ) -> Result<Self, TransportError> {
        endpoint.validate()?;
        if secret.is_empty() {
            return Err(endpoint.missing_secret_error());
        }
        if secret.expose().bytes().any(|b| b == b'\r' || b == b'\n') {
            return Err(TransportError::InvalidRequest(
                "secret contains invalid header characters".into(),
            ));
        }
        let provider = endpoint.kind.id();
        let config = options.http_config(egress, provider);
        let transport = HttpProviderClient::with_config(config)?;
        transport.authorize_http_url(endpoint.base_url())?;
        Ok(Self {
            endpoint,
            transport,
            secret,
        })
    }

    pub fn from_env(
        endpoint: ProviderEndpoint,
        egress: EgressPolicy,
    ) -> Result<Self, TransportError> {
        Self::from_secret_source(endpoint, egress, &EnvSecrets)
    }

    pub fn from_secret_source(
        endpoint: ProviderEndpoint,
        egress: EgressPolicy,
        secrets: &dyn SecretSource,
    ) -> Result<Self, TransportError> {
        Self::from_secret_source_with_options(endpoint, egress, secrets, ProviderOptions::default())
    }

    pub fn from_secret_source_with_options(
        endpoint: ProviderEndpoint,
        egress: EgressPolicy,
        secrets: &dyn SecretSource,
        options: ProviderOptions,
    ) -> Result<Self, TransportError> {
        let secret = resolve_secret(&endpoint, secrets)?;
        Self::new(endpoint, egress, secret, options)
    }

    pub fn with_secret(
        endpoint: ProviderEndpoint,
        egress: EgressPolicy,
        secret: SecretString,
    ) -> Result<Self, TransportError> {
        Self::new(endpoint, egress, secret, ProviderOptions::default())
    }

    pub fn endpoint(&self) -> &ProviderEndpoint {
        &self.endpoint
    }

    pub fn with_retry(mut self, retry: crate::retry::RetryPolicy) -> Self {
        self.transport = self.transport.with_retry(retry);
        self
    }

    fn prepare(
        &self,
        request: &ChatRequest,
        stream: bool,
    ) -> Result<PreparedRequest, TransportError> {
        match self.endpoint.kind {
            ProviderKind::OpenAi | ProviderKind::OpenAiCompatible | ProviderKind::Qwen => {
                openai::build_request(&self.endpoint, request, &self.secret, stream)
            }
            ProviderKind::Anthropic => {
                anthropic::build_request(&self.endpoint, request, &self.secret, stream)
            }
            ProviderKind::Gemini => {
                gemini::build_request(&self.endpoint, request, &self.secret, stream)
            }
        }
    }

    fn decode_response(&self, value: &Value) -> Result<ChatResponse, TransportError> {
        match self.endpoint.kind {
            ProviderKind::OpenAi | ProviderKind::OpenAiCompatible | ProviderKind::Qwen => {
                openai::decode_response(value)
            }
            ProviderKind::Anthropic => anthropic::decode_response(value),
            ProviderKind::Gemini => gemini::decode_response(value),
        }
    }

    fn sanitize(&self, error: TransportError) -> TransportError {
        sanitize_error(error, &self.secret)
    }

    pub async fn chat(&self, request: &ChatRequest) -> Result<ChatResponse, TransportError> {
        self.chat_with_cancel(request, &CancelToken::new()).await
    }

    pub async fn chat_with_cancel(
        &self,
        request: &ChatRequest,
        cancel: &CancelToken,
    ) -> Result<ChatResponse, TransportError> {
        let prepared = self.prepare(request, false)?;
        let headers = prepared.header_refs();
        let value = self
            .transport
            .post_json_cancellable(&prepared.url, &headers, &prepared.body, cancel)
            .await
            .map_err(|e| self.sanitize(e))?;
        self.decode_response(&value).map_err(|e| self.sanitize(e))
    }

    pub async fn stream_chat<F>(
        &self,
        request: &ChatRequest,
        cancel: &CancelToken,
        mut on_event: F,
    ) -> Result<ChatResponse, TransportError>
    where
        F: FnMut(ChatStreamEvent),
    {
        let prepared = self.prepare(request, true)?;
        let headers = prepared.header_refs();
        let mut accumulator = ChatAccumulator::new();
        let mut decoder = Decoder::new(self.endpoint.kind);
        let secret = self.secret.expose();
        let result = self
            .transport
            .stream_sse_cancellable(&prepared.url, &headers, &prepared.body, cancel, |event| {
                match decoder.decode(&event) {
                    Ok((events, control)) => {
                        for event in events {
                            accumulator.apply(&event);
                            on_event(event);
                        }
                        Ok(control)
                    }
                    Err(message) => {
                        let safe = redact_text(&message, &[secret]);
                        on_event(ChatStreamEvent::Error(safe.clone()));
                        Err(TransportError::Stream(safe))
                    }
                }
            })
            .await;
        result.map_err(|e| self.sanitize(e))?;
        if let Some(usage) = decoder.finish_usage() {
            let event = ChatStreamEvent::Usage(usage);
            accumulator.apply(&event);
            on_event(event);
        }
        let done = ChatStreamEvent::Done(decoder.stop_reason());
        accumulator.apply(&done);
        on_event(done);
        Ok(accumulator.finish())
    }
}
