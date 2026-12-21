use super::*;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "fuyu-builtin-mig-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn install_fake_target(plugins_dir: &Path, version: &str) {
    let pkg_dir = plugins_dir
        .join("packages")
        .join("@fuyu")
        .join("base-desktop-widgets");
    fs::create_dir_all(pkg_dir.join("dist")).expect("pkg dist");
    fs::write(pkg_dir.join("dist").join("host.js"), "export function apply() {}\n")
        .expect("host.js");
    fs::write(
        pkg_dir.join("package.json"),
        serde_json::to_string_pretty(&json!({
            "name": "@fuyu/base-desktop-widgets",
            "version": version,
            "fuyu": { "host": "dist/host.js" }
        }))
        .expect("json"),
    )
    .expect("write package.json");
}

#[test]
fn shared_renamed_json_registers_desktop_widgets_to_base_desktop_widgets() {
    assert_eq!(
        renamed_target("desktop-widgets"),
        Some("@fuyu/base-desktop-widgets")
    );
    assert_eq!(
        renamed_source("@fuyu/base-desktop-widgets"),
        Some("desktop-widgets")
    );
    assert_eq!(renamed_target("unknown"), None);
    let specs = effective_specs(Some("desktop-widgets=2"));
    let dw = specs
        .iter()
        .find(|s| s.old_id == "desktop-widgets")
        .expect("spec");
    assert_eq!(dw.stage, 2);
}

#[test]
fn stage_1_verifies_without_superseding_and_stage_2_copies_data_rewrites_yml_and_preserves_old() {
    let scratch = ScratchDir::new("stage12");
    let dir = scratch.path();
    fs::create_dir_all(dir.join("data").join("desktop-widgets").join("sub")).expect("data dir");
    fs::write(
        dir.join("data").join("desktop-widgets").join("display-id-salt"),
        "salt-123\n",
    )
    .expect("salt");
    fs::write(
        dir.join("data")
            .join("desktop-widgets")
            .join("sub")
            .join("preset.json"),
        "{\"ok\":true}\n",
    )
    .expect("preset");
    fs::write(
        dir.join("plugins.yml"),
        "- id: desktop-widgets\n  config:\n    density: compact\n",
    )
    .expect("yml");
    fs::write(
        dir.join("keybindings.json"),
        "{\"desktop-widgets\":{\"toggle\":\"Alt+W\"}}\n",
    )
    .expect("keybindings");
    install_fake_target(dir, "1.0.0");

    let snap1 = prepare_before_host(dir, Some("1"), 1000);
    assert!(snap1.superseded.is_empty());
    let state1 = read_migration_state(dir);
    assert_eq!(
        state1.entries["desktop-widgets"]["phase"],
        json!("stage1-verified")
    );
    assert_eq!(
        state1.entries["desktop-widgets"]["activeOwner"],
        json!("desktop-widgets")
    );

    let snap2 = prepare_before_host(dir, Some("2"), 2000);
    assert_eq!(
        snap2.superseded.get("desktop-widgets").map(String::as_str),
        Some("@fuyu/base-desktop-widgets")
    );
    assert!(snap2.external_disabled.is_empty());

    let yml = fs::read_to_string(dir.join("plugins.yml")).expect("read yml");
    assert!(yml.contains("- id: desktop-widgets"));
    assert!(yml.contains("- id: \"@fuyu/base-desktop-widgets\""));
    assert_eq!(
        fs::read_to_string(
            dir.join("data")
                .join("@fuyu")
                .join("base-desktop-widgets")
                .join("display-id-salt")
        )
        .expect("copied salt"),
        "salt-123\n"
    );
    assert_eq!(
        fs::read_to_string(
            dir.join("data")
                .join("@fuyu")
                .join("base-desktop-widgets")
                .join("config.json")
        )
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok()),
        Some(json!({ "density": "compact" }))
    );
    let kb: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("keybindings.json")).expect("kb"))
            .expect("kb json");
    assert_eq!(
        kb["@fuyu/base-desktop-widgets"]["toggle"],
        json!("Alt+W")
    );
    assert_eq!(kb["desktop-widgets"]["toggle"], json!("Alt+W"));

    let snap_down = prepare_before_host(dir, Some("1"), 3000);
    assert!(snap_down.superseded.is_empty());
    assert!(dir
        .join("data")
        .join("desktop-widgets")
        .join("display-id-salt")
        .exists());
}

#[test]
fn stage_2_offline_stays_on_builtin_and_stage_3_retires_builtin_reversibly() {
    let scratch = ScratchDir::new("offline-stage3");
    let dir = scratch.path();

    let snap2 = prepare_before_host(dir, Some("2"), 1000);
    assert!(snap2.superseded.is_empty());
    assert!(snap2.retired.is_empty());

    let snap3 = prepare_before_host(dir, Some("3"), 2000);
    assert_eq!(
        snap3.superseded.get("desktop-widgets").map(String::as_str),
        Some("@fuyu/base-desktop-widgets")
    );
    assert!(snap3.retired.contains("desktop-widgets"));
    assert!(snap3.external_disabled.contains("@fuyu/base-desktop-widgets"));

    let snap2_back = prepare_before_host(dir, Some("2"), 3000);
    assert!(snap2_back.superseded.is_empty());
    assert!(snap2_back.retired.is_empty());
}
