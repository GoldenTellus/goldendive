//! `goldendive models [list|status|config] [--json] ...` provider/model listing.
//! Provider API key values are never printed; only configuration and presence flags are shown.
#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::time::Duration;

use gd_config::{Config, ProcessEnv, SecretEnv};
use serde_json::{json, Value};

use crate::args::{self, split_flag};
use crate::config;
use crate::http_client;
use crate::CliError;

pub fn help() -> String {
    [
        "usage: goldendive models [list|status|config] [--json] [--home DIR] [--config PATH]",
        "       [--provider NAME] [--url URL] [--token TOKEN] [--token-env VAR] [--timeout-ms N]",
        "  list (default)  list configured providers/models and key presence (never values)",
        "  config          show non-secret effective config (poll, traces, allowlists)",
        "  --url URL       read /providers from a loopback control-plane server instead of local config",
        "  --provider NAME filter local provider list by name",
        "  --json          machine-readable JSON output",
    ]
    .join("\n")
}

const DEFAULT_TIMEOUT_MS: u64 = 5_000;

pub fn run(args: &[String]) -> Result<String, CliError> {
    let mut subcommand = "list";
    let mut subcommand_set = false;
    let mut json = false;
    let mut home: Option<String> = None;
    let mut config_path: Option<String> = None;
    let mut provider_filter: Option<String> = None;
    let mut url: Option<String> = None;
    let mut token: Option<String> = None;
    let mut token_env: Option<String> = None;
    let mut timeout_ms = DEFAULT_TIMEOUT_MS;
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if let Some((flag, inline)) = split_flag(arg) {
            match flag {
                "--json" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--json takes no value".into()));
                    }
                    json = true;
                }
                "--home" => home = Some(args::option_value(args, &mut i, inline, "--home")?),
                "--config" => {
                    config_path = Some(args::option_value(args, &mut i, inline, "--config")?);
                }
                "--provider" => {
                    provider_filter = Some(args::option_value(args, &mut i, inline, "--provider")?);
                }
                "--url" => url = Some(args::option_value(args, &mut i, inline, "--url")?),
                "--token" => token = Some(args::option_value(args, &mut i, inline, "--token")?),
                "--token-env" => {
                    token_env = Some(args::option_value(args, &mut i, inline, "--token-env")?);
                }
                "--timeout-ms" => {
                    let value = args::option_value(args, &mut i, inline, "--timeout-ms")?;
                    timeout_ms = args::parse_u64(&value, "--timeout-ms")?;
                    if timeout_ms == 0 {
                        return Err(CliError::InvalidArgs(
                            "--timeout-ms must be positive".into(),
                        ));
                    }
                }
                other => return Err(CliError::InvalidArgs(format!("unknown flag {other}"))),
            }
        } else {
            match arg.as_str() {
                "list" | "status" if !subcommand_set => {
                    subcommand = "list";
                    subcommand_set = true;
                }
                "config" if !subcommand_set => {
                    subcommand = "config";
                    subcommand_set = true;
                }
                other => {
                    return Err(CliError::InvalidArgs(format!(
                        "unexpected argument {other}"
                    )))
                }
            }
        }
        i += 1;
    }
    if url.is_some() && (provider_filter.is_some() || subcommand == "config") {
        if provider_filter.is_some() {
            return Err(CliError::InvalidArgs(
                "--provider cannot be combined with --url".into(),
            ));
        }
        if subcommand == "config" {
            return Err(CliError::InvalidArgs(
                "config cannot be combined with --url".into(),
            ));
        }
    }
    let timeout = Duration::from_millis(timeout_ms);
    if let Some(url) = url {
        let token = http_client::resolve_client_token(token.as_deref(), token_env.as_deref())?;
        let body = http_client::get_json(&url, "/providers", token.as_deref(), timeout)?;
        return Ok(format_remote_providers(&body, json));
    }
    let paths = config::resolve_paths(home.as_deref())?;
    let explicit = config_path.map(PathBuf::from);
    let (cfg, cfg_path, loaded) = config::load_config(explicit.as_deref(), &paths)?;
    if subcommand == "config" {
        return Ok(format_config(&cfg, &cfg_path, loaded, json));
    }
    let mut providers = provider_views(&cfg);
    if let Some(filter) = provider_filter {
        providers.retain(|p| {
            p["name"]
                .as_str()
                .is_some_and(|name| name.eq_ignore_ascii_case(&filter))
        });
    }
    Ok(format_providers(&providers, &cfg, &cfg_path, loaded, json))
}

fn provider_views(cfg: &Config) -> Vec<Value> {
    cfg.providers
        .iter()
        .map(|provider| {
            let key_configured = provider
                .api_key_env
                .as_deref()
                .map(|name| {
                    ProcessEnv
                        .get(name)
                        .is_some_and(|value| !value.trim().is_empty())
                })
                .unwrap_or(false);
            json!({
                "name": provider.name,
                "model": provider.model,
                "base_url": provider.base_url,
                "convention": provider.convention,
                "stream": provider.stream,
                "live": provider.live,
                "api_key_env": provider.api_key_env,
                "key_configured": key_configured,
            })
        })
        .collect()
}

fn format_providers(
    providers: &[Value],
    cfg: &Config,
    cfg_path: &std::path::Path,
    loaded: bool,
    json_out: bool,
) -> String {
    if json_out {
        return json!({
            "source": "config",
            "config_path": cfg_path.display().to_string(),
            "config_loaded": loaded,
            "default_provider": cfg.provider,
            "providers": providers,
            "count": providers.len(),
        })
        .to_string();
    }
    if providers.is_empty() {
        return format!(
            "models: no providers configured (config={}, loaded={loaded})",
            cfg_path.display()
        );
    }
    let mut out = vec![format!(
        "models: {} provider(s) (config={}, default={})",
        providers.len(),
        cfg_path.display(),
        cfg.provider.as_deref().unwrap_or("none")
    )];
    for p in providers {
        out.push(format!(
            "provider={} model={} base_url={} convention={} stream={} live={} key_configured={}",
            p["name"].as_str().unwrap_or(""),
            p["model"].as_str().unwrap_or(""),
            p["base_url"].as_str().unwrap_or(""),
            p["convention"].as_str().unwrap_or(""),
            p["stream"].as_bool().unwrap_or(false),
            p["live"].as_bool().unwrap_or(false),
            p["key_configured"].as_bool().unwrap_or(false),
        ));
    }
    out.join("\n")
}

fn format_config(cfg: &Config, cfg_path: &std::path::Path, loaded: bool, json_out: bool) -> String {
    let providers = provider_views(cfg);
    if json_out {
        return json!({
            "source": "config",
            "config_path": cfg_path.display().to_string(),
            "config_loaded": loaded,
            "default_provider": cfg.provider,
            "poll_ms": cfg.poll_ms,
            "traces": cfg.traces,
            "allowed_providers": cfg.allowed_providers,
            "allowed_deciders": cfg.allowed_deciders,
            "providers": providers,
            "provider_count": providers.len(),
        })
        .to_string();
    }
    [
        format!("config={}", cfg_path.display()),
        format!("loaded={loaded}"),
        format!(
            "default_provider={}",
            cfg.provider.as_deref().unwrap_or("none")
        ),
        format!("poll_ms={}", cfg.poll_ms),
        format!("traces={}", cfg.traces),
        format!("allowed_providers={}", cfg.allowed_providers.join(",")),
        format!("allowed_deciders={}", cfg.allowed_deciders.join(",")),
        format!("provider_count={}", providers.len()),
    ]
    .join("\n")
}

fn format_remote_providers(body: &Value, json_out: bool) -> String {
    if json_out {
        return body.to_string();
    }
    let providers = body
        .get("providers")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if providers.is_empty() {
        return "models: no providers reported by control plane".into();
    }
    let mut out = vec![format!(
        "models: {} provider(s) from control plane",
        providers.len()
    )];
    for p in &providers {
        out.push(format!(
            "provider={} model={} base_url={} key_configured={}",
            p.get("name").and_then(Value::as_str).unwrap_or(""),
            p.get("model").and_then(Value::as_str).unwrap_or(""),
            p.get("base_url").and_then(Value::as_str).unwrap_or(""),
            p.get("api_key_configured")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        ));
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_home() -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!("gd-cli-models-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn write_config(home: &std::path::Path) -> PathBuf {
        let dir = gd_platform::StatePaths::for_home(home, gd_platform::PlatformKind::current())
            .config_dir;
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(
            &path,
            r#"{"provider":"demo","poll_ms":300,"traces":true,"allowed_providers":["demo"],"providers":[{"name":"demo","base_url":"https://example.test/v1","model":"demo-model","api_key_env":"GD_CLI_MODELS_KEY_XYZ","convention":"pixels"}]}"#,
        )
        .unwrap();
        path
    }

    #[test]
    fn lists_models_and_never_prints_key_values() {
        let home = temp_home();
        write_config(&home);
        std::env::set_var("GD_CLI_MODELS_KEY_XYZ", "sk-super-secret-key-value");
        let out = run(&["--home".into(), home.to_string_lossy().into()]).unwrap();
        let json_out = run(&[
            "list".into(),
            "--home".into(),
            home.to_string_lossy().into(),
            "--json".into(),
        ])
        .unwrap();
        let cfg_out = run(&[
            "config".into(),
            "--home".into(),
            home.to_string_lossy().into(),
            "--json".into(),
        ])
        .unwrap();
        std::env::remove_var("GD_CLI_MODELS_KEY_XYZ");
        assert!(out.contains("provider=demo model=demo-model"));
        assert!(out.contains("key_configured=true"));
        assert!(!out.contains("sk-super-secret-key-value"));
        let value: Value = serde_json::from_str(&json_out).unwrap();
        assert_eq!(value["count"], 1);
        assert_eq!(value["providers"][0]["key_configured"], true);
        assert_eq!(
            value["providers"][0]["api_key_env"],
            "GD_CLI_MODELS_KEY_XYZ"
        );
        assert!(!json_out.contains("sk-super-secret-key-value"));
        let cfg: Value = serde_json::from_str(&cfg_out).unwrap();
        assert_eq!(cfg["poll_ms"], 300);
        assert_eq!(cfg["traces"], true);
        assert_eq!(cfg["default_provider"], "demo");
        assert!(!cfg_out.contains("sk-super-secret-key-value"));
        let filtered = run(&[
            "--home".into(),
            home.to_string_lossy().into(),
            "--provider".into(),
            "other".into(),
        ])
        .unwrap();
        assert!(filtered.contains("no providers configured"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn missing_config_is_empty_and_bad_args_rejected() {
        let home = temp_home();
        let out = run(&["--home".into(), home.to_string_lossy().into()]).unwrap();
        assert!(out.contains("no providers configured"));
        let json_out = run(&[
            "--home".into(),
            home.to_string_lossy().into(),
            "--json".into(),
        ])
        .unwrap();
        let value: Value = serde_json::from_str(&json_out).unwrap();
        assert_eq!(value["count"], 0);
        assert!(matches!(
            run(&["--bogus".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        assert!(matches!(
            run(&["config".into(), "extra".into()]),
            Err(CliError::InvalidArgs(_))
        ));
        let _ = fs::remove_dir_all(&home);
    }
}
