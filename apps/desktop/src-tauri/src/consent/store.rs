//! Bounded owner-only consent file I/O and validation helpers.

use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use super::{
    ConsentError, ConsentRecord, CONSENT_SCHEMA_VERSION, MAX_CONSENT_BYTES, MAX_RECIPIENTS,
    MAX_RECIPIENT_LEN,
};

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(1)
        .max(1)
}

pub(super) fn normalize_recipients(raw: &[String]) -> Result<Vec<String>, ConsentError> {
    if raw.len() > MAX_RECIPIENTS {
        return Err(ConsentError::invalid(
            "invalid_recipients",
            format!("at most {MAX_RECIPIENTS} recipients are allowed"),
        ));
    }
    let mut values = Vec::with_capacity(raw.len());
    for item in raw {
        let trimmed = item.trim().to_ascii_lowercase();
        if !is_valid_host_name(&trimmed) {
            return Err(ConsentError::invalid(
                "invalid_recipients",
                "recipient must be a bounded DNS host name",
            ));
        }
        values.push(trimmed);
    }
    values.sort();
    values.dedup();
    Ok(values)
}

pub(super) fn is_valid_host_name(host: &str) -> bool {
    if host.is_empty()
        || host.len() > MAX_RECIPIENT_LEN
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains("..")
    {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    })
}

pub(super) fn reject_symlink_target(path: &Path) -> Result<(), ConsentError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(ConsentError::invalid(
            "insecure_consent_file",
            "consent file must not be a symlink",
        )),
        Ok(meta) if !meta.is_file() => {
            Err(ConsentError::internal("consent path is not a regular file"))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(ConsentError::internal(format!(
            "inspect consent file: {error}"
        ))),
    }
}

pub(super) fn read_record(path: &Path) -> Result<Option<ConsentRecord>, String> {
    if let Some(dir) = path.parent() {
        if !validate_existing_private_dir(dir)? {
            return Ok(None);
        }
    }
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("inspect consent file: {error}")),
    };
    if meta.file_type().is_symlink() {
        return Err("consent file must not be a symlink".into());
    }
    if !meta.is_file() {
        return Err("consent path is not a regular file".into());
    }
    if meta.len() > MAX_CONSENT_BYTES {
        return Err("consent file is too large".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err("consent file must be owner-only (0600)".into());
        }
    }
    let bytes = std::fs::read(path).map_err(|error| format!("read consent file: {error}"))?;
    if bytes.len() as u64 > MAX_CONSENT_BYTES {
        return Err("consent file is too large".into());
    }
    if std::str::from_utf8(&bytes).is_err() {
        return Err("consent file is not UTF-8".into());
    }
    let record: ConsentRecord =
        serde_json::from_slice(&bytes).map_err(|error| format!("invalid consent JSON: {error}"))?;
    validate_record(&record)?;
    Ok(Some(record))
}

fn validate_record(record: &ConsentRecord) -> Result<(), String> {
    if record.schema_version != CONSENT_SCHEMA_VERSION {
        return Err(format!(
            "unsupported consent schema version {}",
            record.schema_version
        ));
    }
    if !record.acknowledged {
        return Err("consent is not acknowledged".into());
    }
    if record.agreed_at_ms == 0 {
        return Err("consent agreedAtMs must be positive".into());
    }
    let normalized = normalize_recipients(&record.recipients).map_err(|error| error.message)?;
    if normalized != record.recipients {
        return Err("consent recipients are not normalized".into());
    }
    Ok(())
}

pub(super) fn write_atomic(path: &Path, text: &str) -> Result<(), ConsentError> {
    let dir = path
        .parent()
        .ok_or_else(|| ConsentError::internal("consent path has no parent directory"))?;
    ensure_private_dir(dir)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("consent.json");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let temp = dir.join(format!(".{file_name}.tmp-{}-{nanos}", std::process::id()));
    let result = (|| {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&temp)
            .map_err(|error| ConsentError::internal(format!("create temp consent: {error}")))?;
        file.write_all(text.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|error| ConsentError::internal(format!("write consent: {error}")))?;
        drop(file);
        std::fs::rename(&temp, path)
            .map_err(|error| ConsentError::internal(format!("replace consent: {error}")))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn ensure_private_dir(dir: &Path) -> Result<(), ConsentError> {
    if let Ok(meta) = std::fs::symlink_metadata(dir) {
        validate_private_dir(&meta).map_err(ConsentError::invalid_for_dir)?;
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder.create(dir).map_err(|error| {
            ConsentError::internal(format!("create state dir {}: {error}", dir.display()))
        })?;
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir).map_err(|error| {
            ConsentError::internal(format!("create state dir {}: {error}", dir.display()))
        })?;
    }
    let meta = std::fs::symlink_metadata(dir).map_err(|error| {
        ConsentError::internal(format!("inspect state dir {}: {error}", dir.display()))
    })?;
    validate_private_dir(&meta).map_err(ConsentError::invalid_for_dir)
}

pub(super) fn validate_existing_private_dir(dir: &Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            validate_private_dir(&meta)?;
            Ok(true)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("inspect consent directory: {error}")),
    }
}

fn validate_private_dir(meta: &std::fs::Metadata) -> Result<(), String> {
    if meta.file_type().is_symlink() {
        return Err("consent directory must not be a symlink".into());
    }
    if !meta.is_dir() {
        return Err("consent directory path is not a directory".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err("consent directory must be owner-only (0700)".into());
        }
    }
    Ok(())
}
