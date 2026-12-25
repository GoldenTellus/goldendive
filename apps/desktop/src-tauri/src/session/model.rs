//! Optional one-shot model planner using gd-agent's real BYOK `ModelPlanner`.
//!
//! Only used for prose that has no executable line commands. Missing config,
//! missing key or provider errors return an honest structured error; there is
//! no fake plan and no key material in messages.

use std::path::PathBuf;

use gd_agent::{
    AgentPlanner, ModelPlanner, ModelPlannerConfig, NoopAgentEvents, PlanRequest, PlannerContext,
};
use gd_config::Config;
use gd_model::{CancelToken, EgressPolicy, EnvSecrets, ProviderOptions};
use gd_protocol::Mode;

use crate::session::planner::{sanitize, ModelLinePlanner};
use crate::session::util::block_on;

pub struct ConfiguredModelPlanner {
    config_path: PathBuf,
}

impl ConfiguredModelPlanner {
    pub fn new(config_path: impl Into<PathBuf>) -> Self {
        Self {
            config_path: config_path.into(),
        }
    }

    fn plan_once(&self, instruction: &str, mode: Mode) -> Result<String, String> {
        let cfg = Config::from_file(&self.config_path).map_err(|error| {
            format!(
                "no usable provider config at {}: {}",
                self.config_path.display(),
                error.message()
            )
        })?;
        let name = cfg
            .provider
            .as_deref()
            .or_else(|| (cfg.providers.len() == 1).then(|| cfg.providers[0].name.as_str()))
            .or_else(|| cfg.providers.first().map(|provider| provider.name.as_str()))
            .ok_or_else(|| "no provider configured for the model planner".to_string())?;
        let provider = cfg
            .provider(name)
            .ok_or_else(|| format!("unknown provider {name}"))?;
        let mut egress = EgressPolicy::for_provider(provider.name.clone());
        for allowed in &cfg.allowed_providers {
            egress = egress.with_provider(allowed.clone());
        }
        if let Some(host) = host_from_url(&provider.base_url) {
            egress = egress.with_host(host);
        }
        let mut planner = ModelPlanner::from_config(
            &cfg,
            Some(&provider.name),
            &EnvSecrets,
            egress,
            ProviderOptions::default(),
            ModelPlannerConfig::default(),
        )
        .map_err(|error| format!("model planner unavailable: {error}"))?;

        let request = PlanRequest {
            instruction,
            turn: 0,
            feedback: "",
        };
        let cancel = CancelToken::new();
        let events = NoopAgentEvents;
        let reply = block_on(async {
            let ctx = PlannerContext {
                request: &request,
                messages: &[],
                events: &events,
                cancel: &cancel,
                mode: Some(mode),
                width: None,
                height: None,
            };
            planner.plan_turn(ctx).await
        })
        .map_err(|error| format!("model planner failed: {error}"))?;

        let mut lines = String::new();
        for call in &reply.tool_calls {
            let line = gd_agent::tool_call_to_line(call)
                .map_err(|error| format!("model tool call rejected: {error}"))?;
            lines.push_str(&line);
            lines.push('\n');
        }
        if !reply.text.trim().is_empty() {
            if !lines.is_empty() && !lines.ends_with('\n') {
                lines.push('\n');
            }
            lines.push_str(&reply.text);
        }
        if lines.trim().is_empty() {
            return Err("model planner returned no line commands".into());
        }
        Ok(lines)
    }
}

impl ModelLinePlanner for ConfiguredModelPlanner {
    fn plan_lines(&self, instruction: &str, mode: Mode) -> Result<String, String> {
        self.plan_once(instruction, mode)
            .map_err(|message| sanitize(&message))
    }
}

/// Extract the host from an http(s) base URL without adding a URL dependency.
fn host_from_url(url: &str) -> Option<String> {
    let rest = url.split_once("://").map(|(_, rest)| rest)?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host).trim();
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_extraction_handles_ports_and_userinfo() {
        assert_eq!(
            host_from_url("https://api.openai.com/v1").as_deref(),
            Some("api.openai.com")
        );
        assert_eq!(
            host_from_url("https://user@example.test:8443/v1").as_deref(),
            Some("example.test")
        );
        assert_eq!(host_from_url("not a url"), None);
    }
}
