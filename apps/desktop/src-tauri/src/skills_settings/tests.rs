use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::playbooks::MAX_SKILL_FILE_BYTES;
use super::SkillsSettingsService;

static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(format!(
            "/tmp/gd-skills-settings-{}-{label}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        Self(path)
    }

    fn playbooks(&self) -> PathBuf {
        self.0.join("playbooks")
    }

    fn plugins(&self) -> PathBuf {
        self.0.join("plugins")
    }

    fn service(&self) -> SkillsSettingsService {
        SkillsSettingsService::with_dirs(self.playbooks(), self.plugins())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn make_dir(path: &Path) {
    std::fs::create_dir_all(path).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).unwrap();
}

fn skill_text(name: &str, description: &str, triggers: &str, body: &str) -> String {
    format!("---\nname: {name}\ndescription: {description}\ntriggers: {triggers}\nplaybook: true\n---\n{body}")
}

fn manifest_json(id: &str) -> String {
    serde_json::json!({
        "id": id,
        "name": "Plugin",
        "version": "1.2.3",
        "api_version": 1,
        "min_goldendive": "1.0.0",
        "license": "MIT",
        "source": "original",
        "actions": [
            {"id": format!("{id}.one"), "summary": "first", "guide": "guide one", "mutating": false},
            {"id": format!("{id}.two"), "summary": "second", "guide": "guide two", "mutating": true}
        ],
        "permissions": {"apps": ["Finder"], "needs_foreground": true, "writes_files": false, "network": false}
    })
    .to_string()
}

#[test]
fn missing_dirs_are_read_only_missing_views() {
    let temp = TempDir::new("missing");
    let view = temp.service().view();
    assert_eq!(view.playbooks.state, "missing");
    assert!(!view.playbooks.exists);
    assert!(view.playbooks.skills.is_empty());
    assert_eq!(view.plugins.state, "missing");
    assert!(!view.plugins.exists);
    assert!(view.plugins.plugins.is_empty());
    assert!(!temp.playbooks().exists());
    assert!(!temp.plugins().exists());
    assert_eq!(view.catalog.version, 2);
    assert!(view.catalog.core_entries > 0);
    assert_eq!(view.catalog.plugin_actions, 0);
    assert!(view.note.contains("Read-only local discovery"));
}

#[test]
fn parses_local_and_synced_skills_and_marks_overridden() {
    let temp = TempDir::new("parse");
    make_dir(&temp.playbooks());
    make_dir(&temp.playbooks().join("synced"));
    std::fs::write(
        temp.playbooks().join("jianying.md"),
        skill_text(
            "jianying-rebuild",
            "Rebuild a draft",
            "剪映, draft、 rebuild",
            "# Steps\nDo this.\n",
        ),
    )
    .unwrap();
    std::fs::write(
        temp.playbooks().join("synced").join("jianying.md"),
        skill_text("Jianying-Rebuild", "Synced copy", "剪映", "synced body"),
    )
    .unwrap();
    std::fs::write(
        temp.playbooks().join("synced").join("other.md"),
        skill_text("Other Skill", "Other", "alpha", "other body"),
    )
    .unwrap();
    std::fs::write(temp.playbooks().join("notes.txt"), "ignored").unwrap();

    let service = temp.service();
    let view = service.view();
    assert_eq!(view.playbooks.state, "ok");
    assert!(view.playbooks.exists);
    assert_eq!(view.playbooks.skills.len(), 3);
    let local = view
        .playbooks
        .skills
        .iter()
        .find(|skill| skill.id == "local:jianying")
        .unwrap();
    assert_eq!(local.name, "jianying-rebuild");
    assert_eq!(local.description, "Rebuild a draft");
    assert_eq!(local.triggers, vec!["剪映", "draft", "rebuild"]);
    assert_eq!(local.source, "local");
    assert_eq!(local.file, "jianying.md");
    assert!(!local.overridden);
    assert_eq!(local.chars, "# Steps\nDo this.".chars().count());

    let synced = view
        .playbooks
        .skills
        .iter()
        .find(|skill| skill.id == "synced:jianying")
        .unwrap();
    assert!(synced.overridden);
    assert_eq!(synced.source, "synced");
    assert_eq!(synced.file, "synced/jianying.md");
    let other = view
        .playbooks
        .skills
        .iter()
        .find(|skill| skill.id == "synced:other")
        .unwrap();
    assert!(!other.overridden);

    let detail = service.read("local:jianying").unwrap();
    assert_eq!(detail.id, "local:jianying");
    assert_eq!(detail.body, "# Steps\nDo this.");
    assert!(!detail.truncated);
    assert_eq!(detail.triggers, vec!["剪映", "draft", "rebuild"]);
}

#[test]
fn body_is_capped_at_8000_chars_and_marked_truncated() {
    let temp = TempDir::new("cap");
    make_dir(&temp.playbooks());
    std::fs::write(
        temp.playbooks().join("big.md"),
        skill_text("Big Skill", "big", "big", &"a".repeat(9000)),
    )
    .unwrap();
    let service = temp.service();
    let view = service.view();
    assert_eq!(view.playbooks.skills[0].chars, 8000);
    let detail = service.read("local:big").unwrap();
    assert!(detail.truncated);
    assert_eq!(detail.body.chars().count(), 8000);
}

#[test]
fn invalid_files_are_surfaced_without_hiding_valid_skills() {
    let temp = TempDir::new("invalid");
    make_dir(&temp.playbooks());
    std::fs::write(
        temp.playbooks().join("good.md"),
        skill_text("Good", "ok", "good", "body"),
    )
    .unwrap();
    std::fs::write(temp.playbooks().join("no-front.md"), "just body").unwrap();
    std::fs::write(
        temp.playbooks().join("unterminated.md"),
        "---\nname: X\nbody",
    )
    .unwrap();
    std::fs::write(
        temp.playbooks().join("no-name.md"),
        "---\ndescription: x\n---\nbody",
    )
    .unwrap();
    std::fs::write(
        temp.playbooks().join("bad-line.md"),
        "---\nnot a pair\n---\nbody",
    )
    .unwrap();
    std::fs::write(temp.playbooks().join("latin1.md"), [0xff, 0xfe, 0xfd]).unwrap();
    std::fs::write(
        temp.playbooks().join("huge.md"),
        vec![b'x'; (MAX_SKILL_FILE_BYTES + 1) as usize],
    )
    .unwrap();

    let view = temp.service().view();
    assert_eq!(view.playbooks.state, "ok");
    assert_eq!(view.playbooks.skills.len(), 1);
    assert_eq!(view.playbooks.skills[0].id, "local:good");
    let codes: Vec<&str> = view
        .playbooks
        .errors
        .iter()
        .map(|error| error.code.as_str())
        .collect();
    for expected in [
        "missing_frontmatter",
        "unterminated_frontmatter",
        "missing_name",
        "invalid_frontmatter",
        "invalid_utf8",
        "skill_too_large",
    ] {
        assert!(
            codes.contains(&expected),
            "missing error code {expected}: {codes:?}"
        );
    }
    let json = serde_json::to_string(&view).unwrap();
    assert!(json.contains("\"overridden\":false"));
    assert!(json.contains("\"coreEntries\""));
}

#[test]
fn symlink_playbooks_root_and_files_fail_closed() {
    let temp = TempDir::new("symlink");
    let real = temp.0.join("real-playbooks");
    make_dir(&real);
    std::fs::write(
        real.join("good.md"),
        skill_text("Good", "ok", "good", "body"),
    )
    .unwrap();
    std::os::unix::fs::symlink(&real, temp.playbooks()).unwrap();
    let service = temp.service();
    let view = service.view();
    assert_eq!(view.playbooks.state, "invalid");
    assert!(view.playbooks.error.as_deref().unwrap().contains("symlink"));
    assert!(view.playbooks.skills.is_empty());

    let unsafe_root = TempDir::new("symlink-file");
    make_dir(&unsafe_root.playbooks());
    let outside = unsafe_root.0.join("outside.md");
    std::fs::write(&outside, skill_text("Outside", "x", "x", "secret")).unwrap();
    std::os::unix::fs::symlink(&outside, unsafe_root.playbooks().join("linked.md")).unwrap();
    let view = unsafe_root.service().view();
    assert_eq!(view.playbooks.state, "ok");
    assert!(view.playbooks.skills.is_empty());
    assert_eq!(view.playbooks.errors[0].code, "unsafe_file");
    assert!(!serde_json::to_string(&view).unwrap().contains("secret"));
}

#[test]
fn plugins_report_valid_and_invalid_manifests_and_actions_count() {
    let temp = TempDir::new("plugins");
    make_dir(&temp.playbooks());
    make_dir(&temp.plugins());
    make_dir(&temp.plugins().join("good"));
    std::fs::write(
        temp.plugins().join("good").join("manifest.json"),
        manifest_json("good"),
    )
    .unwrap();
    make_dir(&temp.plugins().join("bad"));
    std::fs::write(temp.plugins().join("bad").join("manifest.json"), "{").unwrap();
    make_dir(&temp.plugins().join("empty"));

    let view = temp.service().view();
    assert_eq!(view.playbooks.state, "ok");
    assert!(view.playbooks.skills.is_empty());
    assert_eq!(view.plugins.state, "ok");
    assert_eq!(view.plugins.plugins.len(), 2);
    let good = view
        .plugins
        .plugins
        .iter()
        .find(|plugin| plugin.dir_name == "good")
        .unwrap();
    assert!(good.valid);
    assert_eq!(good.id.as_deref(), Some("good"));
    assert_eq!(good.version.as_deref(), Some("1.2.3"));
    assert_eq!(good.license.as_deref(), Some("MIT"));
    assert_eq!(good.actions.len(), 2);
    assert_eq!(good.actions[1].id, "good.two");
    assert!(good.actions[1].mutating);
    let permissions = good.permissions.as_ref().unwrap();
    assert_eq!(permissions.apps, vec!["Finder"]);
    assert!(permissions.needs_foreground);
    assert!(!permissions.writes_files);

    let bad = view
        .plugins
        .plugins
        .iter()
        .find(|plugin| plugin.dir_name == "bad")
        .unwrap();
    assert!(!bad.valid);
    assert_eq!(bad.error_code.as_deref(), Some("plugin_parse_error"));
    assert!(bad.error.is_some());
    assert_eq!(view.catalog.plugin_actions, 2);
}

#[test]
fn symlink_plugins_root_fails_closed() {
    let temp = TempDir::new("plugins-symlink");
    let real = temp.0.join("real-plugins");
    make_dir(&real);
    std::os::unix::fs::symlink(&real, temp.plugins()).unwrap();
    let view = temp.service().view();
    assert_eq!(view.plugins.state, "invalid");
    assert!(view.plugins.error.as_deref().unwrap().contains("symlink"));
    assert!(view.plugins.plugins.is_empty());
}

#[test]
fn read_validates_ids_and_reports_structured_errors() {
    let temp = TempDir::new("read");
    let service = temp.service();
    let missing = service.read("local:demo").unwrap_err();
    assert_eq!(missing.status, 404);
    assert_eq!(missing.code, "skill_not_found");

    make_dir(&temp.playbooks());
    std::fs::write(
        temp.playbooks().join("demo.md"),
        skill_text("Demo", "d", "demo", "body"),
    )
    .unwrap();
    for bad in [
        "nope",
        "local:",
        "local:../x",
        "local:a/b",
        "other:demo",
        "synced:",
    ] {
        let error = service.read(bad).unwrap_err();
        assert_eq!(error.status, 400, "id {bad}");
        assert_eq!(error.code, "invalid_skill_id");
    }
    let unknown = service.read("local:absent").unwrap_err();
    assert_eq!(unknown.status, 404);
    assert_eq!(unknown.code, "skill_not_found");

    let unavailable = SkillsSettingsService::default();
    let error = unavailable.read("local:demo").unwrap_err();
    assert_eq!(error.status, 503);
    assert_eq!(error.code, "skills_settings_unavailable");
    let view = unavailable.view();
    assert_eq!(view.playbooks.state, "unavailable");
    assert_eq!(view.plugins.state, "unavailable");
}
