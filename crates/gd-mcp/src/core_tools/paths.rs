//! Filesystem path guards shared by core files and document actions.
use std::fs;
use std::path::{Component, Path, PathBuf};

use super::error::{
    backend_error, backend_unavailable, forbidden, invalid, not_found, permission_denied,
};
use crate::registry::ToolError;

pub const MAX_PATH_CHARS: usize = 1024;
const FORBIDDEN_SEGMENTS: [&str; 6] = [".ssh", ".gnupg", ".aws", ".kube", ".config", "keychains"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPath {
    pub path: PathBuf,
    /// Canonical `~/Desktop` or `~/Documents` root used for relative inputs.
    pub root: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct PathGuard {
    home: Option<PathBuf>,
}

enum Normalized {
    Absolute(PathBuf),
    Relative(PathBuf),
}

impl PathGuard {
    pub fn new(home: Option<PathBuf>) -> Self {
        let home = home.map(|home| fs::canonicalize(&home).unwrap_or(home));
        Self { home }
    }

    fn home(&self) -> Result<PathBuf, ToolError> {
        self.home
            .clone()
            .ok_or_else(|| backend_unavailable("home directory is unavailable"))
    }

    fn roots(&self, home: &Path) -> [PathBuf; 2] {
        [home.join("Desktop"), home.join("Documents")]
    }

    /// Resolve an existing path (read/list/rename source).
    pub fn resolve_existing(&self, raw: &str) -> Result<ResolvedPath, ToolError> {
        let home = self.home()?;
        match normalize_input(raw, &home)? {
            Normalized::Absolute(path) => {
                ensure_within(&path, &home)?;
                let canonical = canonicalize_existing(&path)?;
                ensure_within(&canonical, &home)?;
                ensure_not_forbidden(&canonical)?;
                Ok(ResolvedPath {
                    path: canonical,
                    root: None,
                })
            }
            Normalized::Relative(rel) => {
                let candidates: Vec<(PathBuf, PathBuf)> = match root_prefix(&rel) {
                    Some((name, rest)) => {
                        let root = home.join(root_name(&name));
                        vec![(root.join(rest), root)]
                    }
                    None => self
                        .roots(&home)
                        .into_iter()
                        .map(|root| (root.join(&rel), root))
                        .collect(),
                };
                for (candidate, root) in candidates {
                    match fs::symlink_metadata(&candidate) {
                        Ok(_) => {
                            let canonical = match fs::canonicalize(&candidate) {
                                Ok(path) => path,
                                Err(error) => return Err(map_io(error, "path cannot be resolved")),
                            };
                            let canonical_root = fs::canonicalize(&root).unwrap_or(root);
                            if !canonical.starts_with(&canonical_root) {
                                return Err(forbidden(
                                    "path resolves outside ~/Desktop and ~/Documents",
                                ));
                            }
                            ensure_not_forbidden(&canonical)?;
                            return Ok(ResolvedPath {
                                path: canonical,
                                root: Some(canonical_root),
                            });
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                        Err(error) => return Err(map_io(error, "path cannot be accessed")),
                    }
                }
                Err(not_found("path not found under ~/Desktop or ~/Documents"))
            }
        }
    }

    /// Resolve a destination path (may or may not exist; symlinks rejected).
    pub fn resolve_destination(
        &self,
        raw: &str,
        base_root: Option<&Path>,
    ) -> Result<PathBuf, ToolError> {
        let home = self.home()?;
        let (candidate, expected_root) = match normalize_input(raw, &home)? {
            Normalized::Absolute(path) => (path, None),
            Normalized::Relative(rel) => {
                if rel.as_os_str().is_empty() {
                    return Err(invalid("path must name a file or directory"));
                }
                if let Some((name, rest)) = root_prefix(&rel) {
                    if rest.as_os_str().is_empty() {
                        return Err(invalid("path must name a file"));
                    }
                    let root = home.join(root_name(&name));
                    (root.join(rest), Some(root))
                } else if let Some(root) = base_root {
                    (root.join(&rel), Some(root.to_path_buf()))
                } else {
                    let mut chosen = None;
                    for root in self.roots(&home) {
                        let candidate = root.join(&rel);
                        if candidate.parent().is_some_and(|parent| parent.is_dir()) {
                            chosen = Some((candidate, Some(root)));
                            break;
                        }
                    }
                    chosen.ok_or_else(|| {
                        not_found("destination parent not found under ~/Desktop or ~/Documents")
                    })?
                }
            }
        };
        let file_name = candidate
            .file_name()
            .ok_or_else(|| invalid("path must name a file"))?;
        let parent = candidate
            .parent()
            .ok_or_else(|| invalid("path must name a file"))?;
        let canonical_parent = match fs::canonicalize(parent) {
            Ok(path) if path.is_dir() => path,
            Ok(_) => return Err(invalid("destination parent is not a directory")),
            Err(error) => return Err(map_io(error, "destination parent does not exist")),
        };
        ensure_within(&canonical_parent, &home)?;
        if let Some(root) = &expected_root {
            let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.clone());
            if !canonical_parent.starts_with(&canonical_root) {
                return Err(forbidden(
                    "destination resolves outside ~/Desktop and ~/Documents",
                ));
            }
        }
        ensure_not_forbidden(&canonical_parent)?;
        let destination = canonical_parent.join(file_name);
        if let Ok(meta) = fs::symlink_metadata(&destination) {
            if meta.file_type().is_symlink() {
                return Err(forbidden("symlink destinations are not allowed"));
            }
        }
        Ok(destination)
    }
}

fn root_prefix(rel: &Path) -> Option<(String, PathBuf)> {
    let mut components = rel.components();
    let Component::Normal(first) = components.next()? else {
        return None;
    };
    let name = first.to_string_lossy().into_owned();
    if !name.eq_ignore_ascii_case("desktop") && !name.eq_ignore_ascii_case("documents") {
        return None;
    }
    let mut rest = PathBuf::new();
    for component in components {
        rest.push(component.as_os_str());
    }
    Some((name, rest))
}

fn root_name(name: &str) -> &'static str {
    if name.eq_ignore_ascii_case("desktop") {
        "Desktop"
    } else {
        "Documents"
    }
}

fn normalize_input(raw: &str, home: &Path) -> Result<Normalized, ToolError> {
    if raw.is_empty() {
        return Err(invalid("input.path: must not be empty"));
    }
    if raw.chars().count() > MAX_PATH_CHARS {
        return Err(invalid(format!(
            "input.path: exceeds {MAX_PATH_CHARS} characters"
        )));
    }
    if raw.chars().any(|c| c.is_control()) {
        return Err(invalid("input.path: control characters are not allowed"));
    }
    if raw.split(['/', '\\']).any(|segment| segment == "..") {
        return Err(forbidden("'..' path traversal is not allowed"));
    }
    let path = if raw == "~" {
        home.to_path_buf()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        home.join(rest)
    } else if raw.starts_with('~') {
        return Err(invalid("input.path: ~user expansion is not supported"));
    } else {
        PathBuf::from(raw)
    };
    if path.is_absolute() || path.has_root() {
        let normalized = normalize_components(&path)?;
        ensure_not_forbidden(&normalized)?;
        Ok(Normalized::Absolute(normalized))
    } else {
        let normalized = normalize_components(&path)?;
        ensure_not_forbidden(&normalized)?;
        Ok(Normalized::Relative(normalized))
    }
}

fn normalize_components(path: &Path) -> Result<PathBuf, ToolError> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => out.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(forbidden("'..' path traversal is not allowed"));
            }
            Component::Normal(part) => out.push(part),
        }
    }
    Ok(out)
}

fn ensure_within(path: &Path, home: &Path) -> Result<(), ToolError> {
    if path.starts_with(home) {
        Ok(())
    } else {
        Err(forbidden("path must stay within the home directory"))
    }
}

fn ensure_not_forbidden(path: &Path) -> Result<(), ToolError> {
    let names: Vec<String> = path
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().to_ascii_lowercase()),
            _ => None,
        })
        .collect();
    if names
        .iter()
        .any(|name| FORBIDDEN_SEGMENTS.contains(&name.as_str()))
    {
        return Err(forbidden(
            "path contains a forbidden segment (.ssh/.gnupg/.aws/.kube/.config/Keychains)",
        ));
    }
    if names
        .windows(2)
        .any(|pair| pair[0] == "library" && pair[1] == "keychains")
    {
        return Err(forbidden("Library/Keychains is not allowed"));
    }
    Ok(())
}

fn canonicalize_existing(path: &Path) -> Result<PathBuf, ToolError> {
    match fs::canonicalize(path) {
        Ok(canonical) => Ok(canonical),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(not_found("path does not exist"))
        }
        Err(error) => Err(map_io(error, "path cannot be resolved")),
    }
}

fn map_io(error: std::io::Error, context: &str) -> ToolError {
    match error.kind() {
        std::io::ErrorKind::NotFound => not_found(format!("{context}: not found")),
        std::io::ErrorKind::PermissionDenied => {
            permission_denied(format!("{context}: permission denied"))
        }
        _ => backend_error(format!("{context}: {error}")),
    }
}
