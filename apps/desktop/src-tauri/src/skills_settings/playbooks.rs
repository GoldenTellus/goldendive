//! Bounded, symlink-safe Markdown playbook/skill scanner for the Skills
//! settings panel. Format matches the OpenSkydive playbook/`SKILL.md` layout:
//! simple frontmatter (`name`, `description`, `triggers`, optional
//! `playbook: true`) followed by a body capped at 8000 characters.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

pub const MAX_PLAYBOOK_CHARS: usize = 8000;
pub const MAX_SKILLS_PER_DIR: usize = 64;
pub const MAX_SKILL_FILE_BYTES: u64 = 256 * 1024;

use super::{PlaybookErrorView, SkillRowView};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSkill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub triggers: Vec<String>,
    pub source: String,
    pub file: String,
    pub body: String,
    pub chars: usize,
    pub truncated: bool,
}

pub fn parse_skill_markdown(
    text: &str,
    source: &str,
    stem: &str,
) -> Result<ParsedSkill, (&'static str, String)> {
    let (frontmatter, body) = split_frontmatter(text)?;
    let mut name: Option<String> = None;
    let mut description = String::new();
    let mut triggers: Vec<String> = Vec::new();
    for line in frontmatter.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            return Err((
                "invalid_frontmatter",
                format!("frontmatter line is not key: value: {line}"),
            ));
        };
        let value = unquote(value.trim());
        match key.trim() {
            "name" => {
                if value.is_empty() {
                    return Err(("invalid_frontmatter", "frontmatter name is empty".into()));
                }
                name = Some(value.to_string());
            }
            "description" => description = value.to_string(),
            "triggers" => {
                triggers = value
                    .split([',', '，', '、'])
                    .map(|item| item.trim().to_string())
                    .filter(|item| !item.is_empty())
                    .collect();
            }
            // `playbook: true` and unknown scalar keys are tolerated for format parity.
            _ => {}
        }
    }
    let Some(name) = name else {
        return Err(("missing_name", "frontmatter has no name".into()));
    };
    let body = body.trim().to_string();
    let (body, truncated) = cap_chars(&body, MAX_PLAYBOOK_CHARS);
    let chars = body.chars().count();
    Ok(ParsedSkill {
        id: format!("{source}:{stem}"),
        name,
        description,
        triggers,
        source: source.to_string(),
        file: if source == "synced" {
            format!("synced/{stem}.md")
        } else {
            format!("{stem}.md")
        },
        body,
        chars,
        truncated,
    })
}

fn split_frontmatter(text: &str) -> Result<(&str, &str), (&'static str, String)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rest = text;
    let first = rest.lines().next().unwrap_or("");
    if first.trim_end_matches('\r') != "---" {
        return Err((
            "missing_frontmatter",
            "skill file must start with a --- frontmatter block".into(),
        ));
    }
    let after_first = match rest.find('\n') {
        Some(index) => &rest[index + 1..],
        None => "",
    };
    rest = after_first;
    let mut offset = 0usize;
    for line in rest.split_inclusive('\n') {
        if line.trim_end_matches(['\r', '\n']) == "---" {
            let frontmatter = &rest[..offset];
            let body = &rest[offset + line.len()..];
            return Ok((frontmatter, body));
        }
        offset += line.len();
    }
    Err((
        "unterminated_frontmatter",
        "frontmatter block has no closing ---".into(),
    ))
}

fn unquote(value: &str) -> &str {
    if value.len() >= 2 {
        let bytes = value.as_bytes();
        if (bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\'')
        {
            return &value[1..value.len() - 1];
        }
    }
    value
}

fn cap_chars(text: &str, max: usize) -> (String, bool) {
    match text.char_indices().nth(max) {
        Some((index, _)) => (text[..index].to_string(), true),
        None => (text.to_string(), false),
    }
}

pub struct ScanResult {
    pub skills: Vec<ParsedSkill>,
    pub errors: Vec<PlaybookErrorView>,
}

/// Scan a playbooks root: local `*.md` files plus `synced/*.md`. Missing root
/// returns `(None, empty)` without creating it. Symlinked roots fail closed;
/// symlinked/oversized/non-regular files are surfaced in `errors`.
pub fn scan_playbooks(root: &Path) -> Result<Option<ScanResult>, String> {
    let meta = match fs::symlink_metadata(root) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("playbooks directory unreadable: {error}")),
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(
            "playbooks directory must be a real directory (symlinks are not followed)".into(),
        );
    }
    let mut skills = Vec::new();
    let mut errors = Vec::new();
    let local = scan_dir(root, "local", "", &mut errors);
    let synced_root = root.join("synced");
    let synced = match fs::symlink_metadata(&synced_root) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            errors.push(PlaybookErrorView {
                file: "synced".into(),
                code: "invalid_synced_dir".into(),
                error: "synced playbooks path must be a real directory".into(),
            });
            Vec::new()
        }
        Ok(_) => scan_dir(&synced_root, "synced", "synced/", &mut errors),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            errors.push(PlaybookErrorView {
                file: "synced".into(),
                code: "unreadable_synced_dir".into(),
                error: format!("synced playbooks directory unreadable: {error}"),
            });
            Vec::new()
        }
    };
    skills.extend(local);
    skills.extend(synced);
    Ok(Some(ScanResult { skills, errors }))
}

fn scan_dir(
    root: &Path,
    source: &str,
    file_prefix: &str,
    errors: &mut Vec<PlaybookErrorView>,
) -> Vec<ParsedSkill> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) => {
            errors.push(PlaybookErrorView {
                file: file_prefix.trim_end_matches('/').to_string(),
                code: "unreadable_dir".into(),
                error: format!("playbooks directory unreadable: {error}"),
            });
            return Vec::new();
        }
    };
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        files.push(path);
    }
    files.sort();
    if files.len() > MAX_SKILLS_PER_DIR {
        errors.push(PlaybookErrorView {
            file: file_prefix.trim_end_matches('/').to_string(),
            code: "too_many_skills".into(),
            error: format!("more than {MAX_SKILLS_PER_DIR} skill files; extras are not listed"),
        });
        files.truncate(MAX_SKILLS_PER_DIR);
    }
    let mut skills = Vec::new();
    for path in files {
        let Some(file_name) = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
        else {
            errors.push(PlaybookErrorView {
                file: format!("{file_prefix}<non-utf8>"),
                code: "invalid_file_name".into(),
                error: "skill file name is not UTF-8".into(),
            });
            continue;
        };
        let display = format!("{file_prefix}{file_name}");
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("")
            .to_string();
        if stem.is_empty() || stem.contains(':') {
            errors.push(PlaybookErrorView {
                file: display,
                code: "invalid_file_name".into(),
                error: "skill file stem is empty or contains ':'".into(),
            });
            continue;
        }
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(error) => {
                errors.push(PlaybookErrorView {
                    file: display,
                    code: "unreadable_file".into(),
                    error: format!("skill file unreadable: {error}"),
                });
                continue;
            }
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            errors.push(PlaybookErrorView {
                file: display,
                code: "unsafe_file".into(),
                error: "skill file must be a regular non-symlink file".into(),
            });
            continue;
        }
        if meta.len() > MAX_SKILL_FILE_BYTES {
            errors.push(PlaybookErrorView {
                file: display,
                code: "skill_too_large".into(),
                error: format!("skill file exceeds {MAX_SKILL_FILE_BYTES} bytes"),
            });
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                errors.push(PlaybookErrorView {
                    file: display,
                    code: "unreadable_file".into(),
                    error: format!("skill file unreadable: {error}"),
                });
                continue;
            }
        };
        let Ok(text) = String::from_utf8(bytes) else {
            errors.push(PlaybookErrorView {
                file: display,
                code: "invalid_utf8".into(),
                error: "skill file is not UTF-8".into(),
            });
            continue;
        };
        match parse_skill_markdown(&text, source, &stem) {
            Ok(skill) => skills.push(skill),
            Err((code, error)) => errors.push(PlaybookErrorView {
                file: display,
                code: code.into(),
                error,
            }),
        }
    }
    skills
}

pub fn skill_rows(skills: &[ParsedSkill]) -> Vec<SkillRowView> {
    let local_names: HashSet<String> = skills
        .iter()
        .filter(|skill| skill.source == "local")
        .map(|skill| skill.name.to_ascii_lowercase())
        .collect();
    skills
        .iter()
        .map(|skill| SkillRowView {
            id: skill.id.clone(),
            name: skill.name.clone(),
            description: skill.description.clone(),
            source: skill.source.clone(),
            triggers: skill.triggers.clone(),
            overridden: skill.source == "synced"
                && local_names.contains(&skill.name.to_ascii_lowercase()),
            chars: skill.chars,
            file: skill.file.clone(),
        })
        .collect()
}
