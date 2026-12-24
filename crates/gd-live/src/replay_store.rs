use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::replay::ReplayConfig;

pub const MAX_EPISODE_ID_LEN: usize = 64;

/// Opt-in local Skydive replay writer: unencrypted JSONL + index.html in a 0700 directory.
#[derive(Debug)]
pub struct ReplayStore {
    cfg: ReplayConfig,
    dir: PathBuf,
    file: File,
    events: u64,
    bytes: u64,
    stopped: bool,
}

impl ReplayStore {
    /// Start a replay episode. Returns None when replay is disabled.
    pub fn start(
        root: &Path,
        episode_id: &str,
        cfg: ReplayConfig,
    ) -> std::io::Result<Option<Self>> {
        if !cfg.enabled {
            return Ok(None);
        }
        validate_episode_id(episode_id)?;
        ensure_real_dir(root)?;
        let dir = root.join(episode_id);
        if dir.exists() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "replay episode already exists",
            ));
        }
        fs::create_dir(&dir)?;
        set_dir_mode(&dir)?;
        write_index(&dir, episode_id)?;
        let file = open_private_append(&dir.join("events.jsonl"))?;
        Ok(Some(Self {
            cfg,
            dir,
            file,
            events: 0,
            bytes: 0,
            stopped: false,
        }))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
    pub fn events(&self) -> u64 {
        self.events
    }
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// Append one event. Returns false and stops when disabled or capped.
    pub fn record(&mut self, kind: &str, data: Value) -> std::io::Result<bool> {
        if !self.enabled() {
            return Ok(false);
        }
        let mut line =
            serde_json::to_vec(&json!({"seq": self.events + 1, "kind": kind, "data": data}))
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        line.push(b'\n');
        if self.events + 1 > self.cfg.max_events
            || self.bytes.saturating_add(line.len() as u64) > self.cfg.max_bytes
        {
            self.stopped = true;
            return Ok(false);
        }
        self.file.write_all(&line)?;
        self.file.flush()?;
        self.events += 1;
        self.bytes = self.bytes.saturating_add(line.len() as u64);
        Ok(true)
    }

    pub fn stop(&mut self) {
        self.stopped = true;
    }

    fn enabled(&self) -> bool {
        self.cfg.enabled && !self.stopped
    }
}

fn validate_episode_id(id: &str) -> std::io::Result<()> {
    let valid = !id.is_empty()
        && id.len() <= MAX_EPISODE_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && !id.starts_with('.');
    if valid {
        Ok(())
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid replay episode id",
        ))
    }
}

fn ensure_real_dir(dir: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "replay root must be a real directory",
        )),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(dir)?;
            set_dir_mode(dir)
        }
        Err(e) => Err(e),
    }
}

fn set_dir_mode(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

fn open_private_append(path: &Path) -> std::io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.create_new(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let file = opts.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(file)
}

fn write_index(dir: &Path, episode_id: &str) -> std::io::Result<()> {
    let html = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>goldendive replay {episode_id}</title>\n\
         <h1>goldendive Skydive Replay — {episode_id}</h1>\n\
         <p><strong>Warning: this local recording is NOT encrypted.</strong> It may contain audio, screen content and actions. Keep it private and delete it when done.</p>\n\
         <p>Events: <code>events.jsonl</code>. This replay was created only because the owner opted in.</p>\n"
    );
    let path = dir.join("index.html");
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(html.as_bytes())?;
    file.flush()
}
