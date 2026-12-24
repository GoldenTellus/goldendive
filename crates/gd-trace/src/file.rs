use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::trace::{TraceEvent, TraceSink, TRACE_MAX_BYTES};

pub const DEFAULT_MAX_FILES: usize = 4;

/// Append-only redacted JSONL trace sink with rotation and local-only permissions.
#[derive(Debug)]
pub struct FileTraceSink {
    dir: PathBuf,
    max_file_bytes: u64,
    max_files: usize,
}

impl FileTraceSink {
    /// Open/create the trace directory (0700 on Unix) and use `TRACE_MAX_BYTES`.
    pub fn open(dir: impl Into<PathBuf>) -> std::io::Result<Self> {
        Self::open_with(dir, TRACE_MAX_BYTES, DEFAULT_MAX_FILES)
    }

    /// Open/create with explicit per-file byte cap and rotation count.
    pub fn open_with(
        dir: impl Into<PathBuf>,
        max_file_bytes: u64,
        max_files: usize,
    ) -> std::io::Result<Self> {
        if max_file_bytes == 0 || max_files == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "max_file_bytes and max_files must be positive",
            ));
        }
        let dir = dir.into();
        ensure_dir(&dir)?;
        Ok(Self {
            dir,
            max_file_bytes,
            max_files,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn active_path(&self) -> PathBuf {
        self.dir.join("traces.jsonl")
    }

    /// Append one redacted event; rotates when the active file would exceed the cap.
    pub fn write_redacted(&mut self, event: &TraceEvent) -> std::io::Result<()> {
        let redacted = event.redacted();
        let mut line = serde_json::to_vec(&redacted)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        line.push(b'\n');
        if line.len() as u64 > self.max_file_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "trace event exceeds file limit",
            ));
        }
        let active = self.active_path();
        self.check_regular_or_missing(&active)?;
        let current = fs::metadata(&active).map(|m| m.len()).unwrap_or(0);
        if current > 0 && current + line.len() as u64 > self.max_file_bytes {
            self.rotate()?;
        }
        let mut file = open_private_append(&active)?;
        file.write_all(&line)?;
        file.flush()
    }

    fn check_regular_or_missing(&self, path: &Path) -> std::io::Result<()> {
        match fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => {
                Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "trace path must be a regular file",
                ))
            }
            Ok(_) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }

    fn rotate(&self) -> std::io::Result<()> {
        let oldest = self
            .dir
            .join(format!("traces.{}.jsonl", self.max_files - 1));
        if oldest.exists() {
            fs::remove_file(&oldest)?;
        }
        for i in (1..self.max_files.saturating_sub(1)).rev() {
            let from = self.dir.join(format!("traces.{i}.jsonl"));
            let to = self.dir.join(format!("traces.{}.jsonl", i + 1));
            if from.exists() {
                fs::rename(&from, &to)?;
            }
        }
        if self.max_files > 1 {
            let active = self.active_path();
            if active.exists() {
                fs::rename(&active, self.dir.join("traces.1.jsonl"))?;
            }
        } else {
            let active = self.active_path();
            if active.exists() {
                fs::remove_file(&active)?;
            }
        }
        Ok(())
    }
}

impl TraceSink for FileTraceSink {
    fn write(&mut self, event: &TraceEvent) -> Result<(), String> {
        self.write_redacted(event)
            .map_err(|e| format!("trace write failed: {e}"))
    }
}

fn ensure_dir(dir: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "trace dir must be a real directory",
            ))
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => fs::create_dir_all(dir)?,
        Err(e) => return Err(e),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn open_private_append(path: &Path) -> std::io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.create(true).append(true);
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

/// Read up to `limit` redacted events from the active `traces.jsonl` (newest rotation files
/// are not merged; active first). Rejects symlinked files/dirs and malformed lines.
pub fn read_redacted_events(dir: &Path, limit: usize) -> std::io::Result<Vec<TraceEvent>> {
    match fs::symlink_metadata(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "trace dir must be a real directory",
            ))
        }
        Ok(_) => {}
    }
    let active = dir.join("traces.jsonl");
    match fs::symlink_metadata(&active) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "trace path must be a regular file",
            ))
        }
        Ok(_) => {}
    }
    let text = fs::read_to_string(&active)?;
    let mut events = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let event: TraceEvent = serde_json::from_str(line)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        events.push(event.redacted());
        if limit > 0 && events.len() >= limit {
            break;
        }
    }
    Ok(events)
}
