//! Shared update engine state, manifest loading and lifecycle hooks.
#![forbid(unsafe_code)]

use std::path::PathBuf;

use crate::CliError;

use super::http::{fetch_manifest, HttpOptions};
use super::manifest::{Manifest, MAX_MANIFEST_BYTES};
use super::signature::SignatureVerifier;
use super::staging::read_bounded_regular_file;
use super::swap::{
    CodeSignVerifier, LifecycleHook, LifecycleStage, MacCodeSignVerifier, NoopLifecycleHook,
    RealSwap, SwapOps,
};

pub const HOOK_WARNING: &str =
    "service/helper/bridge stop hooks are no-op in this build; stop them manually before applying";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestSource {
    Url(String),
    File(PathBuf),
}

impl ManifestSource {
    pub fn parse(raw: &str) -> Result<Self, CliError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(CliError::InvalidArgs(
                "--manifest must be a URL or file path".into(),
            ));
        }
        if let Some((scheme, _)) = trimmed.split_once("://") {
            let scheme = scheme.to_ascii_lowercase();
            if scheme == "http" || scheme == "https" {
                return Ok(Self::Url(trimmed.to_string()));
            }
            return Err(CliError::InvalidArgs(
                "--manifest only supports https/loopback http URLs or a local file path".into(),
            ));
        }
        Ok(Self::File(PathBuf::from(trimmed)))
    }
}

/// Load, strictly validate and signature-verify a manifest source.
pub fn load_signed_manifest(
    source: &ManifestSource,
    verifier: &dyn SignatureVerifier,
    http: &HttpOptions,
) -> Result<Manifest, CliError> {
    let bytes = match source {
        ManifestSource::Url(url) => fetch_manifest(url, http)?,
        ManifestSource::File(path) => read_bounded_regular_file(path, MAX_MANIFEST_BYTES)
            .map_err(|error| CliError::Io(format!("cannot read manifest file: {error}")))?,
    };
    let manifest = Manifest::parse(&bytes)?;
    verifier.verify(
        &manifest.key_id,
        &manifest.canonical_payload,
        &manifest.signature,
    )?;
    Ok(manifest)
}

pub struct UpdateEngine {
    pub verifier: Box<dyn SignatureVerifier>,
    pub hook: Box<dyn LifecycleHook>,
    pub swap: Box<dyn SwapOps>,
    pub code_sign: Box<dyn CodeSignVerifier>,
    pub http: HttpOptions,
    pub current_version: String,
}

impl UpdateEngine {
    pub fn new(verifier: Box<dyn SignatureVerifier>) -> Self {
        Self {
            verifier,
            hook: Box::new(NoopLifecycleHook),
            swap: Box::new(RealSwap),
            code_sign: Box::new(MacCodeSignVerifier),
            http: HttpOptions::default(),
            current_version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    pub fn with_hook(mut self, hook: Box<dyn LifecycleHook>) -> Self {
        self.hook = hook;
        self
    }

    pub fn with_swap(mut self, swap: Box<dyn SwapOps>) -> Self {
        self.swap = swap;
        self
    }

    pub fn with_code_sign(mut self, code_sign: Box<dyn CodeSignVerifier>) -> Self {
        self.code_sign = code_sign;
        self
    }

    pub fn with_http(mut self, http: HttpOptions) -> Self {
        self.http = http;
        self
    }

    pub fn with_current_version(mut self, version: &str) -> Self {
        self.current_version = version.to_string();
        self
    }

    pub(super) fn stop_hooks(&self) -> Result<(), CliError> {
        let mut stopped = Vec::new();
        for stage in LifecycleStage::STOP {
            match self.hook.run(stage) {
                Ok(()) => stopped.push(stage),
                Err(error) => {
                    for done in stopped.iter().rev() {
                        if let Some(start) = done.matching_start() {
                            let _ = self.hook.run(start);
                        }
                    }
                    return Err(error);
                }
            }
        }
        Ok(())
    }

    pub(super) fn start_hooks(&self) -> Result<(), CliError> {
        for stage in LifecycleStage::START {
            self.hook.run(stage)?;
        }
        Ok(())
    }

    pub(super) fn start_hooks_best_effort(&self) {
        for stage in LifecycleStage::START {
            let _ = self.hook.run(stage);
        }
    }
}

#[derive(Debug, Clone)]
pub struct ApplyRequest {
    pub manifest_source: ManifestSource,
    pub yes: bool,
    pub dry_run: bool,
    pub force: bool,
    pub install_dir: Option<PathBuf>,
    pub update_dir: PathBuf,
}
