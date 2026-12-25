//! CDP page session joining a JSON-RPC client with fixed browser actions.
use serde_json::Value;

use crate::browser::actions;
use crate::browser::error::BrowserError;

use super::client::CdpClient;
use super::discovery::CdpTarget;
use super::http_get::CdpTimeouts;

/// One attached page target. Leases live in [`super::lease::LeaseManager`];
/// this type only owns the transport and performs fixed actions.
pub struct CdpSession {
    client: CdpClient,
    target_id: String,
    enabled: bool,
}

impl CdpSession {
    /// Connect to a validated page target and enable Page/Runtime domains.
    pub fn open(target: &CdpTarget, timeouts: CdpTimeouts) -> Result<Self, BrowserError> {
        let client = CdpClient::connect(&target.ws_url, timeouts)?;
        let mut session = Self::with_client(target.id.clone(), client);
        session.enable()?;
        Ok(session)
    }

    /// Wrap an injected transport/client (tests or custom transports).
    pub fn with_client(target_id: impl Into<String>, client: CdpClient) -> Self {
        Self {
            client,
            target_id: target_id.into(),
            enabled: false,
        }
    }

    pub fn target_id(&self) -> &str {
        &self.target_id
    }

    pub fn client_mut(&mut self) -> &mut CdpClient {
        &mut self.client
    }

    pub fn enable(&mut self) -> Result<(), BrowserError> {
        if self.enabled {
            return Ok(());
        }
        self.client.enable()?;
        self.enabled = true;
        Ok(())
    }

    pub fn click_text(&mut self, text: &str) -> Result<Value, BrowserError> {
        let text = actions::validate_click_text(text)?;
        self.enable()?;
        actions::click_text(&mut self.client, &text)
    }

    pub fn type_text(&mut self, text: &str) -> Result<Value, BrowserError> {
        let text = actions::validate_type_text(text)?;
        self.enable()?;
        actions::type_text(&mut self.client, &text)
    }

    pub fn navigate(&mut self, url: &str) -> Result<Value, BrowserError> {
        let url = actions::validate_navigate_url(url)?;
        self.enable()?;
        actions::navigate(&mut self.client, &url)
    }
}
