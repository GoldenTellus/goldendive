//! Browser action router: policy check + loopback CDP discovery + tab lease,
//! returning a clear native-fallback decision when the browser is disabled or
//! CDP is unavailable (web-route fallback contract for callers).
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::clock::Clock;

use super::actions;
use super::cdp::{
    CdpClient, CdpSession, CdpTimeouts, CdpTransport, DevtoolsEndpoint, LeaseManager, TabLease,
    DEFAULT_LEASE_TTL,
};
use super::error::BrowserError;
use super::policy::BrowserPolicy;
use super::route::{fallback, is_fallback_eligible, select_target};
pub use super::route::{BrowserOutcome, BrowserRequest, RouteDecision};

/// Injectable factory used for real websocket sessions or test transports.
pub type TransportFactory =
    Arc<dyn Fn(&str, &CdpTimeouts) -> Result<Box<dyn CdpTransport>, BrowserError> + Send + Sync>;

/// Browser controller wired with policy, leases, timeouts and a transport.
pub struct BrowserController {
    policy: BrowserPolicy,
    leases: LeaseManager,
    timeouts: CdpTimeouts,
    transport: Option<TransportFactory>,
}

impl BrowserController {
    pub fn new(policy: BrowserPolicy) -> Self {
        Self {
            policy,
            leases: LeaseManager::new(DEFAULT_LEASE_TTL),
            timeouts: CdpTimeouts::default(),
            transport: None,
        }
    }

    pub fn with_leases(mut self, leases: LeaseManager) -> Self {
        self.leases = leases;
        self
    }

    pub fn with_lease_ttl(mut self, ttl: Duration) -> Self {
        self.leases = LeaseManager::new(ttl);
        self
    }

    pub fn with_lease_clock(mut self, ttl: Duration, clock: Arc<dyn Clock>) -> Self {
        self.leases = LeaseManager::with_clock(ttl, clock);
        self
    }

    pub fn with_timeouts(mut self, timeouts: CdpTimeouts) -> Self {
        self.timeouts = timeouts;
        self
    }

    pub fn with_transport_factory(mut self, factory: TransportFactory) -> Self {
        self.transport = Some(factory);
        self
    }

    pub fn policy(&self) -> &BrowserPolicy {
        &self.policy
    }

    pub fn leases(&self) -> &LeaseManager {
        &self.leases
    }

    /// Resolve policy + endpoint to CDP or a native fallback decision. Hard
    /// refusals (high-risk app, non-loopback/credentialed endpoint) are errors.
    pub fn resolve_route(
        &self,
        request: &BrowserRequest<'_>,
    ) -> Result<RouteDecision, BrowserError> {
        if let Some(app) = request.app {
            self.policy.check_browser_app(app)?;
        }
        self.policy
            .check_browser_app(request.browser.app_bundle())?;
        if let Err(error) = self.policy.check(request.browser, request.source) {
            if matches!(error.code, "browser_off" | "mcp_browser_off") {
                return Ok(RouteDecision::FallbackNative {
                    code: error.code,
                    message: error.message,
                });
            }
            return Err(error);
        }
        match request.endpoint {
            Some(raw) => Ok(RouteDecision::Cdp {
                endpoint: DevtoolsEndpoint::parse(raw)?,
            }),
            None => Ok(RouteDecision::FallbackNative {
                code: "cdp_unavailable",
                message: "no loopback DevTools endpoint was provided".into(),
            }),
        }
    }

    /// Resolve the route including a loopback `/json/list` availability probe:
    /// disabled browsers and unreachable/targetless CDP return a native fallback
    /// decision so callers can fall back before attempting an action. Hard
    /// refusals (high-risk app, non-loopback/credentialed endpoint) stay errors.
    pub fn resolve_available_route(
        &self,
        request: &BrowserRequest<'_>,
    ) -> Result<RouteDecision, BrowserError> {
        match self.resolve_route(request)? {
            RouteDecision::FallbackNative { code, message } => {
                Ok(RouteDecision::FallbackNative { code, message })
            }
            RouteDecision::Cdp { endpoint } => match endpoint.page_targets(self.timeouts) {
                Ok(_) => Ok(RouteDecision::Cdp { endpoint }),
                Err(error) if is_fallback_eligible(error.code) => {
                    Ok(RouteDecision::FallbackNative {
                        code: error.code,
                        message: error.message,
                    })
                }
                Err(error) => Err(error),
            },
        }
    }

    /// List actionable page tabs via loopback `/json/list`.
    pub fn list_tabs(&self, request: &BrowserRequest<'_>) -> Result<BrowserOutcome, BrowserError> {
        let endpoint = match self.resolve_route(request)? {
            RouteDecision::Cdp { endpoint } => endpoint,
            RouteDecision::FallbackNative { code, message } => {
                return Ok(fallback("list_tabs", code, message));
            }
        };
        let targets = match endpoint.list_targets(self.timeouts) {
            Ok(targets) => targets,
            Err(error) => return self.map_fallback_or_err("list_tabs", error),
        };
        let tabs: Vec<Value> = targets
            .iter()
            .map(|target| {
                json!({
                    "id": target.id,
                    "title": target.title,
                    "url": target.url,
                    "leased_by": self.leases.holder(&target.id),
                })
            })
            .collect();
        Ok(BrowserOutcome::Executed {
            action: "list_tabs",
            result: json!({"tabs": tabs, "count": tabs.len()}),
            target_id: None,
            lease: None,
        })
    }

    pub fn click_text(
        &self,
        request: &BrowserRequest<'_>,
        text: &str,
    ) -> Result<BrowserOutcome, BrowserError> {
        let text = actions::validate_click_text(text)?;
        self.run_session_action(request, "click_text", |session| session.click_text(&text))
    }

    pub fn type_text(
        &self,
        request: &BrowserRequest<'_>,
        text: &str,
    ) -> Result<BrowserOutcome, BrowserError> {
        let text = actions::validate_type_text(text)?;
        self.run_session_action(request, "type", |session| session.type_text(&text))
    }

    pub fn navigate(
        &self,
        request: &BrowserRequest<'_>,
        url: &str,
    ) -> Result<BrowserOutcome, BrowserError> {
        let url = actions::validate_navigate_url(url)?;
        self.run_session_action(request, "navigate", |session| session.navigate(&url))
    }

    /// Explicit lease renewal for an owner (TTL refresh).
    pub fn renew_lease(&self, target_id: &str, owner: &str) -> Result<TabLease, BrowserError> {
        self.leases.renew(target_id, owner)
    }

    /// Explicit lease release.
    pub fn release_lease(&self, target_id: &str, owner: &str) -> Result<(), BrowserError> {
        self.leases.release(target_id, owner)
    }

    fn run_session_action(
        &self,
        request: &BrowserRequest<'_>,
        action: &'static str,
        run: impl FnOnce(&mut CdpSession) -> Result<Value, BrowserError>,
    ) -> Result<BrowserOutcome, BrowserError> {
        let endpoint = match self.resolve_route(request)? {
            RouteDecision::Cdp { endpoint } => endpoint,
            RouteDecision::FallbackNative { code, message } => {
                return Ok(fallback(action, code, message));
            }
        };
        let targets = match endpoint.list_targets(self.timeouts) {
            Ok(targets) => targets,
            Err(error) => return self.map_fallback_or_err(action, error),
        };
        let target = match select_target(&targets, request.target) {
            Ok(target) => target,
            Err(error) => return self.map_fallback_or_err(action, error),
        };
        let target_id = target.id.clone();
        let ws_url = target.ws_url.clone();
        // One lease per tab: another owner gets `cdp_lease_denied`.
        let lease = self.leases.acquire(&target_id, request.owner)?;
        let client = match self.connect_client(&ws_url) {
            Ok(client) => client,
            Err(error) => {
                let _ = self.leases.release(&target_id, request.owner);
                return self.map_fallback_or_err(action, error);
            }
        };
        let mut session = CdpSession::with_client(&target_id, client);
        match run(&mut session) {
            Ok(result) => {
                let lease_json = json!({
                    "target_id": lease.target_id,
                    "owner": lease.owner,
                    "ttl_ms": lease.ttl.as_millis(),
                });
                Ok(BrowserOutcome::Executed {
                    action,
                    result,
                    target_id: Some(target_id),
                    lease: Some(lease_json),
                })
            }
            Err(error) => {
                let _ = self.leases.release(&target_id, request.owner);
                self.map_fallback_or_err(action, error)
            }
        }
    }

    fn connect_client(&self, ws_url: &str) -> Result<CdpClient, BrowserError> {
        match &self.transport {
            Some(factory) => Ok(CdpClient::new(
                factory(ws_url, &self.timeouts)?,
                self.timeouts,
            )),
            None => CdpClient::connect(ws_url, self.timeouts),
        }
    }

    fn map_fallback_or_err(
        &self,
        action: &'static str,
        error: BrowserError,
    ) -> Result<BrowserOutcome, BrowserError> {
        if is_fallback_eligible(error.code) {
            Ok(fallback(action, error.code, error.message))
        } else {
            Err(error)
        }
    }
}
