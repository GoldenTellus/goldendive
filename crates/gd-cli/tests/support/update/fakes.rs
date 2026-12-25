#![allow(dead_code)]
#![allow(unused_imports)]

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use gd_cli::update::swap::{
    CodeSignOutcome, CodeSignVerifier, LifecycleHook, LifecycleStage, SwapOps,
};
use gd_cli::update::SignatureVerifier;
use gd_cli::CliError;

pub struct AllowAll;

impl SignatureVerifier for AllowAll {
    fn verify(&self, _key_id: &str, _payload: &[u8], _signature: &[u8]) -> Result<(), CliError> {
        Ok(())
    }
}

pub struct RecordingHook(pub Arc<Mutex<Vec<LifecycleStage>>>);

impl LifecycleHook for RecordingHook {
    fn run(&self, stage: LifecycleStage) -> Result<(), CliError> {
        self.0.lock().unwrap().push(stage);
        Ok(())
    }
}

pub struct NoCodeSign;

impl CodeSignVerifier for NoCodeSign {
    fn verify(&self, _staged: &Path, _is_bundle: bool) -> Result<CodeSignOutcome, CliError> {
        Ok(CodeSignOutcome::SkippedNonBundle)
    }
}

pub struct FailOnceSwap {
    pub fail_call: usize,
    pub calls: AtomicUsize,
}

impl SwapOps for FailOnceSwap {
    fn rename(&self, from: &Path, to: &Path) -> Result<(), CliError> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        if call == self.fail_call {
            return Err(CliError::Io("simulated swap failure".into()));
        }
        std::fs::rename(from, to).map_err(|error| CliError::Io(format!("rename: {error}")))
    }
}

pub fn expected_hook_order() -> Vec<LifecycleStage> {
    vec![
        LifecycleStage::StopHelper,
        LifecycleStage::StopService,
        LifecycleStage::StopBridge,
        LifecycleStage::StartHelper,
        LifecycleStage::StartService,
        LifecycleStage::StartBridge,
    ]
}
