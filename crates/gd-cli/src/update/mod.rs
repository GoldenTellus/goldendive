//! `goldendive update`: consent-safe local status, explicit network check,
//! signed manifest verification, staged download and atomic apply/rollback.
//!
//! Manifest format: JSON object with `manifest_version` (=1), `version`,
//! `channel`, `published_at` (`YYYY-MM-DDTHH:MM:SSZ`), `sha256` (64 hex),
//! `size` (1..=256 MiB), `url` (https or loopback http), optional `notes`,
//! `signature` (base64 Ed25519 over canonical manifest bytes), and `key_id`.
//! Canonical bytes are documented in `manifest.rs`.
//!
//! Artifacts are uncompressed ustar tar archives extracted into a private
//! staging dir; symlinks, hardlinks, traversal and unsupported entry types are
//! rejected. Trusted keys load from `GOLDENDIVE_UPDATE_PUBLIC_KEYS` or
//! `<state-dir>/keys.json`: `{"keys":{"<key_id>":"<base64 32-byte pubkey>"}}`.
//! Signing/notarization credentials and the hosted update domain remain
//! owner-supplied; the default lifecycle hook is a documented no-op.
#![forbid(unsafe_code)]

pub mod apply;
pub mod commands;
pub mod download;
pub mod engine;
pub mod hash;
pub mod http;
pub mod manifest;
pub mod report;
pub mod rollback;
pub mod signature;
pub mod staging;
pub mod swap;
pub mod tar;
mod tar_header;
pub mod url_policy;
pub mod version;

pub use engine::{ApplyRequest, ManifestSource, UpdateEngine};
pub use manifest::{Manifest, ManifestUnsigned};
pub use rollback::RollbackRequest;
pub use signature::{RingVerifier, SignatureVerifier};

use std::path::PathBuf;

use crate::args::{self, split_flag};
use crate::config::resolve_paths_path;
use crate::CliError;

const UPDATE_DIR: &str = "updates";

pub fn help() -> String {
    [
        "usage: goldendive update [status|check|plan|rollback|apply] [options]",
        "  status (default)  local version, paths, staging/backup dirs and manifest configuration",
        "  check             local consent check by default; --network performs an explicit fetch",
        "  plan              read-only update and rollback plan (stops services, verifies, swaps)",
        "  rollback          print the rollback plan without --yes; --yes restores the backup",
        "  apply             verify a signed manifest, stage, verify and atomically apply an update",
        "  --network         allow one network request (only with check; requires --manifest-url",
        "                    or GOLDENDIVE_UPDATE_MANIFEST_URL)",
        "  --manifest-url URL  https (or loopback http) update manifest URL; never printed verbatim",
        "  --manifest URL|file  signed manifest source for apply (https/loopback http or local file)",
        "  --yes             consent to mutating apply/rollback (required unless --dry-run)",
        "  --dry-run         verify the manifest/signature and print the plan; no writes or hooks",
        "  --force           allow applying a version that is not newer than recorded state",
        "  --install-dir DIR target directory replaced atomically (default: <state-dir>/install)",
        "  --state-dir DIR   update state root for staging/backups/state.json/keys.json",
        "  --home DIR / --config PATH  resolve local status paths",
        "  --json            machine-readable JSON output",
        "Signatures fail closed: configure trusted Ed25519 public keys via",
        "GOLDENDIVE_UPDATE_PUBLIC_KEYS or <state-dir>/keys.json (never printed or logged).",
        "No network request happens unless --network, check --network, or apply is passed explicitly.",
        "Lifecycle stop/start hooks are a no-op in this build (explicit limitation); signing",
        "certificates, notarization, update hosting and release signing keys are owner follow-up.",
    ]
    .join("\n")
}

struct Flags {
    command: String,
    json_out: bool,
    home: Option<String>,
    config_path: Option<String>,
    network: bool,
    manifest_url: Option<String>,
    manifest: Option<String>,
    yes: bool,
    dry_run: bool,
    force: bool,
    install_dir: Option<String>,
    state_dir: Option<String>,
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let flags = parse_flags(args)?;
    validate_flags(&flags)?;
    let paths = resolve_paths_path(flags.home.as_deref().map(PathBuf::from).as_deref())?;
    let config_path = flags
        .config_path
        .map(PathBuf::from)
        .unwrap_or_else(|| paths.config_dir.join("config.json"));
    let manifest_url = flags
        .manifest_url
        .or_else(|| std::env::var("GOLDENDIVE_UPDATE_MANIFEST_URL").ok())
        .filter(|value| !value.trim().is_empty());
    let update_dir = match flags.state_dir.as_deref() {
        Some(raw) => staging::safe_absolute_dir(raw, "--state-dir")?,
        None => paths.state_dir.join(UPDATE_DIR),
    };
    commands::dispatch(commands::Context {
        command: flags.command,
        json_out: flags.json_out,
        config_path,
        paths,
        network: flags.network,
        manifest_url,
        manifest: flags.manifest,
        yes: flags.yes,
        dry_run: flags.dry_run,
        force: flags.force,
        install_dir: flags.install_dir,
        update_dir,
    })
}

fn parse_flags(args: &[String]) -> Result<Flags, CliError> {
    let mut flags = Flags {
        command: "status".into(),
        json_out: false,
        home: None,
        config_path: None,
        network: false,
        manifest_url: None,
        manifest: None,
        yes: false,
        dry_run: false,
        force: false,
        install_dir: None,
        state_dir: None,
    };
    let mut subcommand: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if let Some((flag, inline)) = split_flag(arg) {
            match flag {
                "--json" => set_bool(&mut flags.json_out, inline, "--json")?,
                "--network" => set_bool(&mut flags.network, inline, "--network")?,
                "--yes" => set_bool(&mut flags.yes, inline, "--yes")?,
                "--dry-run" => set_bool(&mut flags.dry_run, inline, "--dry-run")?,
                "--force" => set_bool(&mut flags.force, inline, "--force")?,
                "--home" => flags.home = Some(args::option_value(args, &mut i, inline, "--home")?),
                "--config" => {
                    flags.config_path = Some(args::option_value(args, &mut i, inline, "--config")?);
                }
                "--manifest-url" => {
                    flags.manifest_url =
                        Some(args::option_value(args, &mut i, inline, "--manifest-url")?);
                }
                "--manifest" => {
                    flags.manifest = Some(args::option_value(args, &mut i, inline, "--manifest")?);
                }
                "--install-dir" => {
                    flags.install_dir =
                        Some(args::option_value(args, &mut i, inline, "--install-dir")?);
                }
                "--state-dir" => {
                    flags.state_dir =
                        Some(args::option_value(args, &mut i, inline, "--state-dir")?);
                }
                "--check" if subcommand.is_none() => subcommand = Some("check".into()),
                "--plan" if subcommand.is_none() => subcommand = Some("plan".into()),
                other => return Err(CliError::InvalidArgs(format!("unknown flag {other}"))),
            }
        } else {
            match arg.as_str() {
                "status" | "check" | "plan" | "rollback" | "apply" if subcommand.is_none() => {
                    subcommand = Some(arg.clone());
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
    if let Some(command) = subcommand {
        flags.command = command;
    }
    Ok(flags)
}

fn set_bool(slot: &mut bool, inline: Option<&str>, flag: &str) -> Result<(), CliError> {
    if inline.is_some() {
        return Err(CliError::InvalidArgs(format!("{flag} takes no value")));
    }
    *slot = true;
    Ok(())
}

fn validate_flags(flags: &Flags) -> Result<(), CliError> {
    if flags.network && flags.command != "check" {
        return Err(CliError::InvalidArgs(
            "--network is only meaningful with 'update check'".into(),
        ));
    }
    if flags.manifest.is_some() && flags.command != "apply" {
        return Err(CliError::InvalidArgs(
            "--manifest is only meaningful with 'update apply'".into(),
        ));
    }
    if flags.manifest_url.is_some() && flags.command != "check" {
        return Err(CliError::InvalidArgs(
            "--manifest-url is only meaningful with 'update check'".into(),
        ));
    }
    if flags.force && flags.command != "apply" {
        return Err(CliError::InvalidArgs(
            "--force is only meaningful with 'update apply'".into(),
        ));
    }
    let mutating = matches!(flags.command.as_str(), "apply" | "rollback");
    if (flags.yes || flags.dry_run || flags.install_dir.is_some()) && !mutating {
        return Err(CliError::InvalidArgs(
            "--yes, --dry-run and --install-dir are only meaningful with update apply/rollback"
                .into(),
        ));
    }
    if flags.command == "rollback" && flags.dry_run && flags.yes {
        return Err(CliError::InvalidArgs(
            "--dry-run and --yes cannot be combined".into(),
        ));
    }
    Ok(())
}
