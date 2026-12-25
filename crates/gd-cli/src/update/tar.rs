//! Minimal safe ustar tar extraction for update payloads.
//!
//! Accepts only regular files and directories with ustar magic, verifies header
//! checksums, rejects symlinks/hardlinks/device nodes, absolute paths, `..`
//! components, backslashes and control characters, and enforces entry/byte
//! bounds before writing anything into the private staging directory.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

use crate::CliError;

use super::tar_header::{parse_name, parse_octal, safe_join, verify_header, BLOCK};

const MAX_ENTRIES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractSummary {
    pub entries: usize,
    pub files: usize,
    pub dirs: usize,
    pub bytes: u64,
}

pub fn extract_tar(archive: &Path, dest: &Path) -> Result<ExtractSummary, CliError> {
    let meta = fs::symlink_metadata(archive)
        .map_err(|e| CliError::Io(format!("cannot inspect artifact: {e}")))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(CliError::Io(
            "staged artifact must be a regular file".into(),
        ));
    }
    let total_len = meta.len();
    let mut file =
        fs::File::open(archive).map_err(|e| CliError::Io(format!("cannot open artifact: {e}")))?;
    if fs::symlink_metadata(dest).is_ok() {
        return Err(CliError::Io("payload directory already exists".into()));
    }
    super::staging::ensure_private_dir(dest)?;
    let mut reader = BoundedReader::new(&mut file, total_len);
    let mut summary = ExtractSummary {
        entries: 0,
        files: 0,
        dirs: 0,
        bytes: 0,
    };
    let mut seen = BTreeSet::new();
    loop {
        let mut header = [0u8; BLOCK];
        let read = reader.read_block(&mut header)?;
        if !read {
            break;
        }
        if header.iter().all(|&b| b == 0) {
            break;
        }
        verify_header(&header)?;
        let name = parse_name(&header)?;
        let typeflag = header[156];
        let mode = parse_octal(&header[100..108])?;
        let size = parse_octal(&header[124..136])?;
        if summary.entries >= MAX_ENTRIES {
            return Err(CliError::Io("artifact contains too many entries".into()));
        }
        if !seen.insert(name.clone()) {
            return Err(CliError::Io("artifact contains duplicate entries".into()));
        }
        let path = safe_join(dest, &name)?;
        match typeflag {
            b'0' | 0 => {
                summary.files += 1;
                summary.bytes = summary
                    .bytes
                    .checked_add(size)
                    .ok_or_else(|| CliError::Io("artifact size overflow".into()))?;
                ensure_parents(dest, &path)?;
                let executable = mode & 0o111 != 0;
                write_payload_file(&path, &mut reader, size, executable)?;
                reader.skip_padding(size)?;
            }
            b'5' => {
                summary.dirs += 1;
                ensure_payload_dir(&path)?;
            }
            _ => {
                return Err(CliError::Io(
                    "artifact contains unsupported entry type (symlinks are rejected)".into(),
                ))
            }
        }
        summary.entries += 1;
    }
    if summary.entries == 0 {
        return Err(CliError::Io("artifact payload is empty".into()));
    }
    Ok(summary)
}

fn ensure_payload_dir(path: &Path) -> Result<(), CliError> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(CliError::Io(
                "artifact directory conflicts with a file".into(),
            ));
        }
        return Ok(());
    }
    fs::create_dir(path).map_err(|e| CliError::Io(format!("cannot create payload dir: {e}")))?;
    super::staging::set_mode(path, 0o700)
}

fn ensure_parents(dest: &Path, path: &Path) -> Result<(), CliError> {
    let relative = path
        .strip_prefix(dest)
        .map_err(|_| CliError::Io("artifact entry escapes payload".into()))?;
    let Some(parent) = relative.parent() else {
        return Ok(());
    };
    let mut current = dest.to_path_buf();
    for component in parent.components() {
        current.push(component);
        ensure_payload_dir(&current)?;
    }
    Ok(())
}

fn write_payload_file(
    path: &Path,
    reader: &mut BoundedReader<'_>,
    size: u64,
    executable: bool,
) -> Result<(), CliError> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(CliError::Io(
                "artifact file conflicts with an existing entry".into(),
            ));
        }
        return Err(CliError::Io(
            "artifact contains duplicate file entries".into(),
        ));
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|e| CliError::Io(format!("cannot create payload file: {e}")))?;
    let mut remaining = size;
    let mut buffer = [0u8; 8192];
    while remaining > 0 {
        let take = remaining.min(buffer.len() as u64) as usize;
        reader.read_exact(&mut buffer[..take])?;
        file.write_all(&buffer[..take])
            .map_err(|e| CliError::Io(format!("cannot write payload file: {e}")))?;
        remaining -= take as u64;
    }
    let _ = file.sync_all();
    drop(file);
    super::staging::set_mode(path, if executable { 0o700 } else { 0o600 })
}

struct BoundedReader<'a> {
    inner: &'a mut fs::File,
    remaining: u64,
}

impl<'a> BoundedReader<'a> {
    fn new(inner: &'a mut fs::File, total: u64) -> Self {
        Self {
            inner,
            remaining: total,
        }
    }

    fn read_block(&mut self, block: &mut [u8; BLOCK]) -> Result<bool, CliError> {
        if self.remaining == 0 {
            return Ok(false);
        }
        if self.remaining < BLOCK as u64 {
            return Err(CliError::Io("artifact is truncated".into()));
        }
        self.inner
            .read_exact(block)
            .map_err(|_| CliError::Io("artifact is truncated".into()))?;
        self.remaining -= BLOCK as u64;
        Ok(true)
    }

    fn read_exact(&mut self, buffer: &mut [u8]) -> Result<(), CliError> {
        if self.remaining < buffer.len() as u64 {
            return Err(CliError::Io("artifact is truncated".into()));
        }
        self.inner
            .read_exact(buffer)
            .map_err(|_| CliError::Io("artifact is truncated".into()))?;
        self.remaining -= buffer.len() as u64;
        Ok(())
    }

    fn skip_padding(&mut self, size: u64) -> Result<(), CliError> {
        let pad = (BLOCK as u64 - (size % BLOCK as u64)) % BLOCK as u64;
        let mut buffer = [0u8; BLOCK];
        if pad > 0 {
            self.read_exact(&mut buffer[..pad as usize])?;
        }
        Ok(())
    }
}
