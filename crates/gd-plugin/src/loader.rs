use std::fs;
use std::path::{Path, PathBuf};

use crate::manifest::{Manifest, PluginError};

/// Maximum manifest size accepted from disk (256 KiB).
pub const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
/// Maximum plugin directories scanned by [`scan_plugins_dir`].
pub const MAX_PLUGIN_DIRS: usize = 64;

/// Read and validate `<dir>/manifest.json` without following symlinks.
pub fn load_manifest_dir(dir: &Path) -> Result<Manifest, PluginError> {
    let dir_meta = fs::symlink_metadata(dir)
        .map_err(|e| PluginError::Invalid(format!("plugin directory unreadable: {e}")))?;
    if !dir_meta.is_dir() || dir_meta.file_type().is_symlink() {
        return Err(PluginError::Invalid(
            "plugin path must be a real directory".into(),
        ));
    }
    let canonical_dir = fs::canonicalize(dir)
        .map_err(|e| PluginError::Invalid(format!("plugin directory unresolvable: {e}")))?;
    let manifest_path = canonical_dir.join("manifest.json");
    let meta = fs::symlink_metadata(&manifest_path)
        .map_err(|e| PluginError::Invalid(format!("manifest unreadable: {e}")))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(PluginError::Invalid(
            "manifest.json must be a regular file".into(),
        ));
    }
    if meta.len() > MAX_MANIFEST_BYTES {
        return Err(PluginError::Invalid(format!(
            "manifest.json exceeds {MAX_MANIFEST_BYTES} bytes"
        )));
    }
    let canonical_manifest = fs::canonicalize(&manifest_path)
        .map_err(|e| PluginError::Invalid(format!("manifest unresolvable: {e}")))?;
    if !canonical_manifest.starts_with(&canonical_dir) {
        return Err(PluginError::Invalid(
            "manifest.json escapes the plugin directory".into(),
        ));
    }
    let bytes = fs::read(&manifest_path)
        .map_err(|e| PluginError::Invalid(format!("manifest read failed: {e}")))?;
    let text = String::from_utf8(bytes)
        .map_err(|e| PluginError::Parse(format!("manifest is not UTF-8: {e}")))?;
    Manifest::from_json(&text)
}

/// One entry discovered while scanning a plugins directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedPlugin {
    pub dir: PathBuf,
    pub result: Result<Manifest, PluginError>,
}

/// Scan immediate subdirectories of `root` for `manifest.json`, sorted by path.
/// Symlinked directories are skipped; at most [`MAX_PLUGIN_DIRS`] candidates are examined.
pub fn scan_plugins_dir(root: &Path) -> Result<Vec<ScannedPlugin>, PluginError> {
    let meta = fs::symlink_metadata(root)
        .map_err(|e| PluginError::Invalid(format!("plugins root unreadable: {e}")))?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(PluginError::Invalid(
            "plugins root must be a real directory".into(),
        ));
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(root)
        .map_err(|e| PluginError::Invalid(format!("plugins root unreadable: {e}")))?
    {
        let entry = entry.map_err(|e| PluginError::Invalid(format!("dir entry failed: {e}")))?;
        let path = entry.path();
        if dirs.len() >= MAX_PLUGIN_DIRS {
            break;
        }
        let is_real_dir = entry
            .file_type()
            .map(|t| t.is_dir() && !t.is_symlink())
            .unwrap_or(false);
        if is_real_dir && path.join("manifest.json").exists() {
            dirs.push(path);
        }
    }
    dirs.sort();
    Ok(dirs
        .into_iter()
        .map(|dir| {
            let result = load_manifest_dir(&dir);
            ScannedPlugin { dir, result }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{PluginAction, PluginPermissions, API_VERSION};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("gd-plugin-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn manifest_json(id: &str) -> String {
        let m = Manifest {
            id: id.into(),
            name: "P".into(),
            version: "0.1.0".into(),
            api_version: API_VERSION,
            min_goldendive: "1.0.0".into(),
            license: "MIT".into(),
            source: "original".into(),
            catalog_version: crate::manifest::DEFAULT_CATALOG_VERSION,
            actions: vec![PluginAction {
                id: format!("{id}.run"),
                summary: "s".into(),
                guide: "g".into(),
                mutating: false,
            }],
            permissions: PluginPermissions::default(),
        };
        serde_json::to_string(&m).unwrap()
    }

    #[test]
    fn loads_and_scans_real_plugin_dirs() {
        let root = temp_dir("root");
        let good = root.join("good");
        fs::create_dir_all(&good).unwrap();
        fs::write(good.join("manifest.json"), manifest_json("good")).unwrap();
        let bad = root.join("bad");
        fs::create_dir_all(&bad).unwrap();
        fs::write(bad.join("manifest.json"), "{").unwrap();
        fs::create_dir_all(root.join("empty")).unwrap();

        let loaded = load_manifest_dir(&good).unwrap();
        assert_eq!(loaded.id, "good");
        let scanned = scan_plugins_dir(&root).unwrap();
        assert_eq!(scanned.len(), 2);
        assert_eq!(scanned[0].dir, bad);
        assert!(scanned[0].result.is_err());
        assert_eq!(scanned[1].dir, good);
        assert_eq!(scanned[1].result.as_ref().unwrap().id, "good");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_symlinks_escape_and_oversize_manifests() {
        let root = temp_dir("unsafe");
        let outside = temp_dir("outside");
        fs::write(outside.join("manifest.json"), manifest_json("outside")).unwrap();
        let link = root.join("link");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        #[cfg(unix)]
        {
            assert!(load_manifest_dir(&link).is_err());
            assert!(!scan_plugins_dir(&root)
                .unwrap()
                .iter()
                .any(|p| p.dir == link));
        }
        let big = root.join("big");
        fs::create_dir_all(&big).unwrap();
        fs::write(
            big.join("manifest.json"),
            vec![b' '; MAX_MANIFEST_BYTES as usize + 1],
        )
        .unwrap();
        assert!(load_manifest_dir(&big).is_err());

        // Symlinked manifest file pointing outside is rejected too.
        #[cfg(unix)]
        {
            let linked = root.join("linked-manifest");
            fs::create_dir_all(&linked).unwrap();
            std::os::unix::fs::symlink(outside.join("manifest.json"), linked.join("manifest.json"))
                .unwrap();
            assert!(load_manifest_dir(&linked).is_err());
            let scanned = scan_plugins_dir(&root).unwrap();
            let entry = scanned.iter().find(|p| p.dir == linked).unwrap();
            assert!(entry.result.is_err());
        }
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
    }
}
