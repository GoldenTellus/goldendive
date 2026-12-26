//! `goldendive serve`: loopback MCP HTTP server + control-plane wiring.
#![forbid(unsafe_code)]

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use gd_mcp::health::HealthInfo;
use gd_mcp::origin::OriginPolicy;
use gd_mcp::policy::{AuthPolicy, HttpPolicy, SessionPolicy};
use gd_mcp::{
    AgentTaskRuntime, ControlPlane, CoreToolHandler, McpHttpServer, McpServer, McpSessionStore,
    SessionConfig, TokenStore, DEFAULT_HTTP_TIMEOUT,
};
use gd_plugin::{
    scan_plugins_dir, CompositeExecutor, ExcelExecutor, JianyingExecutor, PluginError,
    PluginExecutor, PluginRegistry, PluginRuntime, SampleExecutor,
};
use gd_protocol::Mode;
use serde_json::{json, Value};

use crate::args::{self, split_flag};
use crate::config::{self, load_config, resolve_paths_path};
use crate::runtime::{self, CliTaskRuntime};
use crate::CliError;

pub fn help() -> String {
    [
        "usage: goldendive serve [options]",
        "start the loopback-only MCP Streamable HTTP server and A-05 control plane",
        "  --port N                 TCP port on the loopback host (default 18790; 0 = ephemeral)",
        "  --host ADDR              loopback IP to bind (default 127.0.0.1)",
        "  --token TOKEN            require bearer auth (>=32 printable ASCII bytes; never printed)",
        "  --token-env VAR          read bearer token from VAR (default when set: GOLDENDIVE_MCP_TOKEN)",
        "  --no-token               explicitly disable bearer auth on loopback",
        "per-client tokens from state_dir/tokens.json are hot-reloaded for /mcp",
        "  (Authorization: Bearer gd_tok_...; scoped to allowedApps, non-/mcp routes 403)",
        "  --origin ORIGIN          allow an extra Origin (repeatable; loopback origins always allowed)",
        "  --reject-origin          refuse any request carrying an Origin header",
        "  --helper-socket PATH     native helper Unix socket (default: state_dir/native.sock)",
        "  --no-helper              do not wire a runtime/helper (control-plane task returns 503)",
        "  --mode MODE              dry-run (default) | guide | background; drive is refused",
        "  --readonly               handler refuses mutating MCP steps",
        "  --config PATH            explicit config.json (default: config_dir/config.json)",
        "  --project-dir PATH       project root for file plugins (Excel/Jianying); without it only sample plugin executes",
        "  --home DIR               resolve config/state paths under DIR",
        "  --json                   startup status line as JSON",
        "graceful shutdown on SIGINT/SIGTERM or POST /shutdown; tokens are never included in output",
    ]
    .join("\n")
}

#[derive(Clone)]
pub struct ServeOptions {
    pub host: IpAddr,
    pub port: u16,
    pub token: Option<String>,
    pub token_env: Option<String>,
    pub no_token: bool,
    pub origins: Vec<String>,
    pub reject_origin: bool,
    pub helper_socket: Option<PathBuf>,
    pub helper_disabled: bool,
    pub helper_token: Option<String>,
    pub mode: Mode,
    pub readonly: bool,
    pub config_path: Option<PathBuf>,
    pub project_dir: Option<PathBuf>,
    pub home: Option<PathBuf>,
    pub connection_timeout: Duration,
    pub sse_keep_alive: Duration,
    pub task_runtime: Option<Arc<dyn AgentTaskRuntime>>,
}

impl Default for ServeOptions {
    fn default() -> Self {
        Self {
            host: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 18790,
            token: None,
            token_env: None,
            no_token: false,
            origins: Vec::new(),
            reject_origin: false,
            helper_socket: None,
            helper_disabled: false,
            helper_token: None,
            mode: Mode::DryRun,
            readonly: false,
            config_path: None,
            project_dir: None,
            home: None,
            connection_timeout: DEFAULT_HTTP_TIMEOUT,
            sse_keep_alive: Duration::from_secs(15),
            task_runtime: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HelperInfo {
    pub socket: Option<String>,
    pub available: bool,
    pub reason: Option<String>,
    pub runtime_wired: bool,
}

#[derive(Debug, Clone)]
pub struct ServeInfo {
    pub addr: SocketAddr,
    pub url: String,
    pub mode: String,
    pub readonly: bool,
    pub auth: &'static str,
    pub origin: String,
    pub helper: HelperInfo,
    pub planner: &'static str,
    pub config_path: String,
    pub config_loaded: bool,
    pub provider_count: usize,
}

impl ServeInfo {
    pub fn to_json(&self) -> Value {
        json!({
            "status": "serving",
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": gd_protocol::PROTOCOL_ID,
            "url": self.url,
            "host": self.addr.ip().to_string(),
            "port": self.addr.port(),
            "loopback_only": true,
            "mode": self.mode,
            "readonly": self.readonly,
            "auth": self.auth,
            "origin": self.origin,
            "helper": {
                "socket": self.helper.socket,
                "available": self.helper.available,
                "reason": self.helper.reason,
                "runtime_wired": self.helper.runtime_wired,
            },
            "planner": self.planner,
            "config_path": self.config_path,
            "config_loaded": self.config_loaded,
            "provider_count": self.provider_count,
            "routes": {
                "mcp": "/mcp",
                "health": "/health",
                "status": "/status",
                "task": "/agent/task",
                "task_approve": "/agent/task/approve",
                "task_stop": "/agent/task/stop",
                "shutdown": "/shutdown",
                "providers": "/providers",
                "guides": "/guides",
                "channel_attach": "/channel/attach",
                "channel_tools": "/channel/tools",
                "channel_call": "/channel/call",
                "browsers": "/browsers",
            },
        })
    }

    pub fn text(&self) -> String {
        let origin = self.origin.as_str();
        let helper = match &self.helper.socket {
            Some(socket) => format!(
                "socket={socket} available={} runtime_wired={}{}",
                self.helper.available,
                self.helper.runtime_wired,
                self.helper
                    .reason
                    .as_ref()
                    .map(|reason| format!(" reason={reason}"))
                    .unwrap_or_default()
            ),
            None => format!(
                "socket=none available=false runtime_wired={}",
                self.helper.runtime_wired
            ),
        };
        [
            format!("serve: listening on {} (loopback-only)", self.url),
            format!(
                "mode={} readonly={} auth={} origin={origin} planner={}",
                self.mode, self.readonly, self.auth, self.planner
            ),
            format!(
                "config={} loaded={} providers={}",
                self.config_path, self.config_loaded, self.provider_count
            ),
            format!("helper: {helper}"),
            "routes: POST/GET/DELETE /mcp, GET /health, GET /status, /agent/task[/approve|/stop], POST /shutdown, /providers, /guides, /channel/attach[|tools|call], /browsers".into(),
        ]
        .join("\n")
    }
}

pub struct ServeHandle {
    info: ServeInfo,
    shutdown: Arc<AtomicBool>,
    join: Option<JoinHandle<std::io::Result<()>>>,
}

impl ServeHandle {
    pub fn info(&self) -> &ServeInfo {
        &self.info
    }

    pub fn shutdown_flag(&self) -> Arc<AtomicBool> {
        self.shutdown.clone()
    }

    pub fn stop(&self) {
        self.shutdown.store(true, Ordering::Relaxed);
    }

    pub fn shutdown(mut self) -> Result<(), CliError> {
        self.shutdown.store(true, Ordering::Relaxed);
        match self.join.take() {
            Some(handle) => join_server(handle),
            None => Ok(()),
        }
    }
}

impl Drop for ServeHandle {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

fn join_server(handle: JoinHandle<std::io::Result<()>>) -> Result<(), CliError> {
    match handle.join() {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(CliError::Io(format!("mcp http server failed: {error}"))),
        Err(_) => Err(CliError::Io("mcp http server thread panicked".into())),
    }
}

fn resolve_serve_auth(options: &ServeOptions) -> Result<AuthPolicy, CliError> {
    if options.no_token {
        if options.token.is_some() || options.token_env.is_some() {
            return Err(CliError::InvalidArgs(
                "--no-token cannot be combined with --token or --token-env".into(),
            ));
        }
        return Ok(AuthPolicy::None);
    }
    if let Some(token) = &options.token {
        return AuthPolicy::from_env_value(Some(token.as_str()))
            .map_err(|error| CliError::InvalidArgs(error.to_string()));
    }
    if let Some(name) = &options.token_env {
        if name.trim().is_empty() {
            return Err(CliError::InvalidArgs(
                "--token-env must not be empty".into(),
            ));
        }
        let value = std::env::var(name).map_err(|_| {
            CliError::InvalidArgs(format!("token environment variable {name} is not set"))
        })?;
        if value.is_empty() {
            return Err(CliError::InvalidArgs(format!(
                "token environment variable {name} is empty"
            )));
        }
        return AuthPolicy::from_env_value(Some(value.as_str()))
            .map_err(|error| CliError::InvalidArgs(error.to_string()));
    }
    AuthPolicy::from_env().map_err(|error| CliError::InvalidArgs(error.to_string()))
}

fn resolve_origin(options: &ServeOptions) -> Result<(OriginPolicy, String), CliError> {
    if options.reject_origin && !options.origins.is_empty() {
        return Err(CliError::InvalidArgs(
            "--reject-origin cannot be combined with --origin".into(),
        ));
    }
    if options.reject_origin {
        return Ok((OriginPolicy::RejectAll, "reject-all".into()));
    }
    if options.origins.is_empty() {
        return Ok((OriginPolicy::LoopbackOnly, "loopback-only".into()));
    }
    Ok((
        OriginPolicy::AllowListed(options.origins.clone()),
        format!("allow-list({})", options.origins.len()),
    ))
}

struct UnavailableProjectExecutor;

impl PluginExecutor for UnavailableProjectExecutor {
    fn execute(
        &self,
        action: &gd_plugin::PluginAction,
        _args: &Value,
    ) -> Result<Value, PluginError> {
        Err(PluginError::Unsupported(format!(
            "plugin action {} requires --project-dir",
            action.id
        )))
    }
}

/// Load valid manifests from `config_dir/plugins` (symlink-safe scanner) and
/// bind the executable verticals. Invalid manifests are skipped; without
/// `--project-dir` only the in-memory sample plugin can execute (file plugins
/// fail closed with an explicit plugin_unsupported error).
fn build_plugin_runtime(
    config_dir: &Path,
    project_dir: Option<&Path>,
) -> Result<Option<Arc<PluginRuntime>>, CliError> {
    let plugins_dir = config_dir.join("plugins");
    let meta = match std::fs::symlink_metadata(&plugins_dir) {
        Ok(meta) => meta,
        Err(_) => return Ok(None),
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Ok(None);
    }
    let scanned = match scan_plugins_dir(&plugins_dir) {
        Ok(scanned) => scanned,
        Err(_) => return Ok(None),
    };
    let mut registry = PluginRegistry::new();
    for entry in scanned {
        if entry.result.is_err() {
            continue;
        }
        let _ = registry.load_from_dir(&entry.dir);
    }
    if registry.manifests().is_empty() {
        return Ok(None);
    }
    let executors: Vec<Box<dyn PluginExecutor>> = match project_dir {
        Some(dir) => {
            let excel = ExcelExecutor::new(dir).map_err(|error| {
                CliError::InvalidArgs(format!("project dir: {}", error.message()))
            })?;
            let jianying = JianyingExecutor::new(dir).map_err(|error| {
                CliError::InvalidArgs(format!("project dir: {}", error.message()))
            })?;
            vec![
                Box::new(SampleExecutor),
                Box::new(excel),
                Box::new(jianying),
            ]
        }
        None => vec![
            Box::new(SampleExecutor),
            Box::new(UnavailableProjectExecutor),
        ],
    };
    Ok(Some(Arc::new(PluginRuntime::from_executor(
        registry,
        CompositeExecutor::new(executors),
    ))))
}

/// Start the loopback server in a background thread and return its handle.
pub fn start(mut options: ServeOptions) -> Result<ServeHandle, CliError> {
    if !options.host.is_loopback() {
        return Err(CliError::InvalidArgs(format!(
            "refusing non-loopback host {}; MCP HTTP is loopback-only",
            options.host
        )));
    }
    let auth = resolve_serve_auth(&options)?;
    let auth_label = match auth {
        AuthPolicy::None => "none",
        AuthPolicy::Bearer(_) => "bearer",
    };
    let (origin_policy, origin_label) = resolve_origin(&options)?;
    let paths = resolve_paths_path(options.home.as_deref())?;
    let (cfg, cfg_path, cfg_loaded) = load_config(options.config_path.as_deref(), &paths)?;
    let helper_path = if options.helper_disabled {
        None
    } else {
        match options.helper_socket.take() {
            Some(path) if !path.as_os_str().is_empty() => Some(path),
            _ => Some(paths.helper_socket.clone()),
        }
    };
    let helper_probe = helper_path
        .as_ref()
        .map(|path| runtime::probe_helper(path, options.helper_token.as_deref()));
    let helper_info = HelperInfo {
        socket: helper_path.as_ref().map(|p| p.display().to_string()),
        available: matches!(&helper_probe, Some(Ok(()))),
        reason: match &helper_probe {
            Some(Ok(())) | None => None,
            Some(Err(reason)) => Some(reason.clone()),
        },
        runtime_wired: false,
    };
    let plugin_runtime = build_plugin_runtime(&paths.config_dir, options.project_dir.as_deref())?;
    let mut probe_handler = CoreToolHandler::new();
    if let Some(runtime) = plugin_runtime.clone() {
        probe_handler = probe_handler.with_plugin_runtime(runtime);
    }
    let catalog = probe_handler.catalog().clone();
    let backend: Option<Arc<dyn gd_mcp::RuntimeBackend>> = helper_path.as_ref().map(|path| {
        Arc::new(runtime::live_backend(path, options.helper_token.clone()))
            as Arc<dyn gd_mcp::RuntimeBackend>
    });
    let runtime: Option<Arc<dyn AgentTaskRuntime>> =
        if let Some(custom) = options.task_runtime.clone() {
            Some(custom)
        } else if let Some(backend) = backend.as_ref() {
            let backend = backend.clone();
            let probe_path = helper_path.clone();
            let probe_token = options.helper_token.clone();
            let task_runtime =
                CliTaskRuntime::new(backend, options.mode).with_probe(move || match &probe_path {
                    Some(path) => runtime::probe_helper(path, probe_token.as_deref()),
                    None => Err("helper socket is not configured".into()),
                });
            Some(Arc::new(task_runtime) as Arc<dyn AgentTaskRuntime>)
        } else {
            None
        };
    let planner = if options.task_runtime.is_some() {
        "custom"
    } else if runtime.is_some() {
        "line-dsl"
    } else {
        "none"
    };
    let shutdown = Arc::new(AtomicBool::new(false));
    let browser_policy = gd_mcp::BrowserPolicy::for_state_paths(&paths);
    let browser_controller = Arc::new(gd_mcp::BrowserController::new(browser_policy.clone()));
    let provider_service =
        gd_config::ProviderConfigService::from_config_path(Some(cfg_path.clone()));
    let memory_service = gd_live::memory::MemorySettingsService::from_path(Some(
        paths.state_dir.join(gd_live::memory::MEMORY_DB_FILE),
    ));
    let mut plane = ControlPlane::default()
        .with_provider_service(provider_service)
        .with_memory_service(memory_service)
        .with_catalog(&catalog)
        .with_browsers(browser_policy)
        .with_shutdown_flag(shutdown.clone());
    if let Some(runtime) = runtime.clone() {
        plane = plane.with_runtime(runtime);
    }
    if let Some(socket) = helper_path.as_ref() {
        let tts: Arc<Mutex<dyn gd_mcp::voice_control::VoiceTtsBackend>> = Arc::new(Mutex::new(
            gd_mcp::voice_control::SocketVoiceTtsBackend::new(
                socket.clone(),
                options.helper_token.clone(),
            ),
        ));
        plane = plane.with_voice_tts(tts);
    }
    let mut health = HealthInfo::default()
        .with_lanes(["shared", "exclusive"])
        .with_anti_detect(json!({"enabled": false}));
    if let Some(model) = cfg
        .provider
        .as_deref()
        .and_then(|name| cfg.provider(name))
        .or_else(|| cfg.providers.first())
        .map(|provider| provider.model.clone())
    {
        health = health.with_model(model);
    }
    let client_usage = Arc::new(gd_mcp::ClientUsageLog::new(
        paths.state_dir.join(gd_mcp::CLIENT_USAGE_FILE),
    ));
    let policy = HttpPolicy::default()
        .with_auth(auth)
        .with_origin(origin_policy)
        .with_session_policy(SessionPolicy::Optional)
        .with_sse_keep_alive(options.sse_keep_alive)
        .with_client_tokens(TokenStore::for_state_paths(&paths));
    let sessions = McpSessionStore::new(SessionConfig::default());
    let http = McpHttpServer::bind(SocketAddr::new(options.host, options.port))
        .map_err(|error| {
            CliError::Io(format!(
                "cannot bind {}:{}: {error}",
                options.host, options.port
            ))
        })?
        .with_timeout(options.connection_timeout)
        .with_policy(policy)
        .with_sessions(sessions)
        .with_health(health)
        .with_control_plane(plane)
        .with_client_usage(client_usage);
    let addr = http.local_addr();
    let info = ServeInfo {
        addr,
        url: format!("http://{addr}"),
        mode: options.mode.as_str().to_string(),
        readonly: options.readonly,
        auth: auth_label,
        origin: origin_label,
        helper: HelperInfo {
            runtime_wired: runtime.is_some(),
            ..helper_info
        },
        planner,
        config_path: cfg_path.display().to_string(),
        config_loaded: cfg_loaded,
        provider_count: cfg.providers.len(),
    };
    let stop = shutdown.clone();
    let handler_config = cfg;
    let handler_catalog = catalog;
    let handler_mode = options.mode;
    let handler_readonly = options.readonly;
    let handler_backend = backend;
    let handler_plugins = plugin_runtime.clone();
    let join = thread::Builder::new()
        .name("goldendive-serve".into())
        .spawn(move || {
            let mut handler = CoreToolHandler::from_config(handler_catalog, &handler_config)
                .with_mode(handler_mode)
                .with_readonly(handler_readonly)
                .with_browser_controller(browser_controller);
            if let Some(runtime) = handler_plugins {
                handler = handler.with_plugin_runtime(runtime);
            }
            if let Some(backend) = handler_backend {
                handler = handler.with_backend(backend);
            }
            let server = McpServer::new(&handler);
            http.run_until(&server, stop)
        })
        .map_err(|error| CliError::Io(format!("cannot spawn server thread: {error}")))?;
    Ok(ServeHandle {
        info,
        shutdown,
        join: Some(join),
    })
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let mut options = ServeOptions::default();
    let mut json = false;
    let mut mode_given = false;
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if let Some((flag, inline)) = split_flag(arg) {
            match flag {
                "--port" => {
                    let value = args::option_value(args, &mut i, inline, "--port")?;
                    options.port = args::parse_u16(&value, "--port")?;
                }
                "--host" => {
                    let value = args::option_value(args, &mut i, inline, "--host")?;
                    options.host = value.parse::<IpAddr>().map_err(|_| {
                        CliError::InvalidArgs(format!(
                            "--host must be an IP address (got '{value}')"
                        ))
                    })?;
                    if !options.host.is_loopback() {
                        return Err(CliError::InvalidArgs(
                            "--host must be a loopback address (127.0.0.1 or ::1)".into(),
                        ));
                    }
                }
                "--token" => {
                    options.token = Some(args::option_value(args, &mut i, inline, "--token")?);
                }
                "--token-env" => {
                    options.token_env =
                        Some(args::option_value(args, &mut i, inline, "--token-env")?);
                }
                "--no-token" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--no-token takes no value".into()));
                    }
                    options.no_token = true;
                }
                "--origin" | "--allow-origin" => {
                    options
                        .origins
                        .push(args::option_value(args, &mut i, inline, flag)?);
                }
                "--reject-origin" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs(
                            "--reject-origin takes no value".into(),
                        ));
                    }
                    options.reject_origin = true;
                }
                "--helper-socket" => {
                    options.helper_socket = Some(PathBuf::from(args::option_value(
                        args,
                        &mut i,
                        inline,
                        "--helper-socket",
                    )?));
                }
                "--no-helper" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--no-helper takes no value".into()));
                    }
                    options.helper_disabled = true;
                }
                "--mode" => {
                    let value = args::option_value(args, &mut i, inline, "--mode")?;
                    options.mode = args::parse_mode(&value)?;
                    mode_given = true;
                }
                "--readonly" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--readonly takes no value".into()));
                    }
                    options.readonly = true;
                }
                "--config" => {
                    options.config_path = Some(PathBuf::from(args::option_value(
                        args, &mut i, inline, "--config",
                    )?));
                }
                "--project-dir" => {
                    options.project_dir = Some(PathBuf::from(args::option_value(
                        args,
                        &mut i,
                        inline,
                        "--project-dir",
                    )?));
                }
                "--home" => {
                    options.home = Some(PathBuf::from(args::option_value(
                        args, &mut i, inline, "--home",
                    )?));
                }
                "--json" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--json takes no value".into()));
                    }
                    json = true;
                }
                other => return Err(CliError::InvalidArgs(format!("unknown flag {other}"))),
            }
        } else {
            return Err(CliError::InvalidArgs(format!("unexpected argument {arg}")));
        }
        i += 1;
    }
    if mode_given && options.mode == Mode::Drive {
        return Err(CliError::InvalidArgs(
            "drive mode requires desktop UI consent and cannot be enabled via serve".into(),
        ));
    }
    if options.token.is_some() && options.no_token {
        return Err(CliError::InvalidArgs(
            "--token cannot be combined with --no-token".into(),
        ));
    }
    if options.token_env.is_some() && options.no_token {
        return Err(CliError::InvalidArgs(
            "--token-env cannot be combined with --no-token".into(),
        ));
    }
    let paths = resolve_paths_path(options.home.as_deref())?;
    if !options.helper_disabled && options.helper_socket.is_none() {
        options.helper_socket = config::helper_socket(None, &paths);
    }
    if options.helper_disabled && options.helper_socket.is_some() {
        return Err(CliError::InvalidArgs(
            "--helper-socket cannot be combined with --no-helper".into(),
        ));
    }
    options.helper_token = config::helper_token();
    let handle = start(options)?;
    let info = handle.info().clone();
    {
        use std::io::Write;
        let mut stdout = std::io::stdout().lock();
        let line = if json {
            info.to_json().to_string()
        } else {
            info.text()
        };
        let _ = writeln!(stdout, "{line}");
        let _ = stdout.flush();
    }
    let shutdown = handle.shutdown_flag();
    wait_for_shutdown(&shutdown)?;
    handle.shutdown()?;
    Ok(if json {
        String::new()
    } else {
        "serve: shut down cleanly".into()
    })
}

fn wait_for_shutdown(shutdown: &AtomicBool) -> Result<(), CliError> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| CliError::Io(format!("cannot build signal runtime: {e}")))?;
    runtime.block_on(async {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{signal, SignalKind};
            let mut terminate = signal(SignalKind::terminate())
                .map_err(|e| CliError::Io(format!("cannot listen for SIGTERM: {e}")))?;
            let ctrl_c = tokio::signal::ctrl_c();
            tokio::pin!(ctrl_c);
            loop {
                if shutdown.load(Ordering::Relaxed) {
                    return Ok(());
                }
                tokio::select! {
                    result = &mut ctrl_c => return result
                        .map_err(|e| CliError::Io(format!("cannot listen for SIGINT: {e}"))),
                    _ = terminate.recv() => return Ok(()),
                    _ = tokio::time::sleep(Duration::from_millis(100)) => {}
                }
            }
        }
        #[cfg(not(unix))]
        {
            let ctrl_c = tokio::signal::ctrl_c();
            tokio::pin!(ctrl_c);
            loop {
                if shutdown.load(Ordering::Relaxed) {
                    return Ok(());
                }
                tokio::select! {
                    result = &mut ctrl_c => return result
                        .map_err(|e| CliError::Io(format!("cannot listen for Ctrl-C: {e}"))),
                    _ = tokio::time::sleep(Duration::from_millis(100)) => {}
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_home(name: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let p =
            std::env::temp_dir().join(format!("gd-cli-serve-{}-{id}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn start_rejects_non_loopback_and_bad_auth() {
        let home = temp_home("bad");
        let options = ServeOptions {
            home: Some(home.clone()),
            host: "192.168.1.10".parse().unwrap(),
            helper_disabled: true,
            ..ServeOptions::default()
        };
        assert!(matches!(start(options), Err(CliError::InvalidArgs(_))));

        let options = ServeOptions {
            home: Some(home.clone()),
            helper_disabled: true,
            token: Some("short".into()),
            ..ServeOptions::default()
        };
        assert!(matches!(start(options), Err(CliError::InvalidArgs(_))));

        let options = ServeOptions {
            home: Some(home.clone()),
            helper_disabled: true,
            reject_origin: true,
            origins: vec!["http://localhost:3000".into()],
            ..ServeOptions::default()
        };
        assert!(matches!(start(options), Err(CliError::InvalidArgs(_))));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn starts_with_ephemeral_port_and_shuts_down() {
        let home = temp_home("ok");
        let options = ServeOptions {
            home: Some(home.clone()),
            port: 0,
            helper_disabled: true,
            ..ServeOptions::default()
        };
        let handle = start(options).unwrap();
        let info = handle.info();
        assert!(info.addr.ip().is_loopback());
        assert_ne!(info.addr.port(), 0);
        assert_eq!(info.auth, "none");
        assert_eq!(info.mode, "dry-run");
        assert_eq!(info.planner, "none");
        assert!(!info.helper.runtime_wired);
        assert!(!info.to_json().to_string().contains("token"));
        handle.shutdown().unwrap();
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn flag_parsing_rejects_conflicts_and_drive() {
        let home = temp_home("flags");
        let h = home.to_string_lossy().into_owned();
        assert!(matches!(
            run(&[
                "--home".into(),
                h.clone(),
                "--token".into(),
                "x".repeat(32),
                "--no-token".into(),
            ]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&[
                "--home".into(),
                h.clone(),
                "--helper-socket".into(),
                "/tmp/a.sock".into(),
                "--no-helper".into(),
            ]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["--home".into(), h.clone(), "--mode".into(), "drive".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["--home".into(), h.clone(), "--port".into(), "x".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["--home".into(), h.clone(), "--bogus".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["--host".into(), "192.168.0.1".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["extra".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        let _ = fs::remove_dir_all(&home);
    }
}
