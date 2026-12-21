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

const TARGET: &str = "@fuyu/base-desktop-widgets";
const TRUSTED_ENTRY: &str = "- id: \"@fuyu/base-desktop-widgets\"\n  source: market\n  official: true\n";

fn specs(stage: u8) -> Vec<RenamedSpec> {
    vec![RenamedSpec {
        old_id: "desktop-widgets".to_owned(),
        target: TARGET.to_owned(),
        stage,
        required_services: vec!["fuyu.desktop-widgets/v1".to_owned()],
    }]
}

fn yml(dir: &Path) -> String {
    fs::read_to_string(dir.join("plugins.yml")).expect("read yml")
}

fn entry(dir: &Path) -> Map<String, Value> {
    read_migration_state(dir).entries["desktop-widgets"].clone()
}

fn block_disabled(text: &str, id: &str) -> bool {
    builtins_file::disabled_ids(text).contains(id)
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
    fs::write(dir.join("plugins.yml"), format!("{}{TRUSTED_ENTRY}", yml(dir))).expect("trusted entry");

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

#[test]
fn an_installed_target_without_a_plugins_yml_entry_is_not_trusted_and_nothing_is_written() {
    let scratch = ScratchDir::new("no-entry");
    let dir = scratch.path();
    fs::create_dir_all(dir.join("data").join("desktop-widgets")).expect("data");
    fs::write(dir.join("data").join("desktop-widgets").join("salt"), "s\n").expect("salt");
    fs::write(dir.join("plugins.yml"), "- id: desktop-widgets\n").expect("yml");
    install_fake_target(dir, "1.0.0");

    let snap = prepare_before_host_with_specs(dir, &specs(2), 1000);
    assert!(snap.superseded.is_empty());
    assert_eq!(entry(dir)["phase"], json!("untrusted-target"));
    assert_eq!(entry(dir)["activeOwner"], json!("desktop-widgets"));
    assert!(entry(dir)["validationError"].as_str().is_some_and(|why| why.contains("plugins.yml")));
    assert_eq!(yml(dir), "- id: desktop-widgets\n");
    assert!(!dir.join("data").join("@fuyu").join("base-desktop-widgets").exists());
}

#[test]
fn an_unreadable_state_keeps_the_builtin_and_is_left_for_the_host_to_report() {
    let scratch = ScratchDir::new("corrupt");
    let dir = scratch.path();
    fs::write(dir.join("plugins.yml"), format!("- id: desktop-widgets\n{TRUSTED_ENTRY}")).expect("yml");
    install_fake_target(dir, "1.0.0");
    fs::write(dir.join(MIGRATION_STATE_FILE), "{not json").expect("state");

    let snap = prepare_before_host_with_specs(dir, &specs(2), 1000);
    assert!(snap.superseded.is_empty());
    assert_eq!(fs::read_to_string(dir.join(MIGRATION_STATE_FILE)).expect("state"), "{not json");
    assert!(read_migration_state(dir).corrupt.is_some());
    assert!(!dir.join("data").join("@fuyu").join("base-desktop-widgets").exists());
}

#[test]
fn a_tampered_state_naming_an_untrusted_target_is_not_superseded() {
    let scratch = ScratchDir::new("tampered");
    let dir = scratch.path();
    fs::write(
        dir.join("plugins.yml"),
        "- id: desktop-widgets\n- id: \"@fuyu/base-desktop-widgets\"\n  source: market\n  official: true\n  unreviewed: true\n",
    )
    .expect("yml");
    install_fake_target(dir, "1.0.0");
    let mut state = MigrationState::default();
    let mut forged = Map::new();
    forged.insert("target".to_owned(), json!(TARGET));
    forged.insert("phase".to_owned(), json!("stage2-active"));
    forged.insert("activeOwner".to_owned(), json!(TARGET));
    state.entries.insert("desktop-widgets".to_owned(), forged);
    write_migration_state(dir, &state).expect("forge");

    assert!(snapshot_with_specs(dir, &specs(2)).superseded.is_empty());
}

#[test]
fn the_on_off_switch_moves_to_the_target_on_takeover_and_back_on_downgrade() {
    let scratch = ScratchDir::new("switch");
    let dir = scratch.path();
    fs::write(dir.join("plugins.yml"), format!("- id: desktop-widgets\n  disabled: true\n{TRUSTED_ENTRY}")).expect("yml");
    install_fake_target(dir, "1.0.0");

    let snap = prepare_before_host_with_specs(dir, &specs(2), 1000);
    assert!(snap.superseded.contains_key("desktop-widgets"));
    assert!(block_disabled(&yml(dir), TARGET));
    assert!(snap.external_disabled.contains(TARGET));

    let enabled = builtins_file::set_disabled(&yml(dir), TARGET, false).expect("enable target");
    fs::write(dir.join("plugins.yml"), enabled).expect("write");
    let snap_down = prepare_before_host_with_specs(dir, &specs(1), 2000);
    assert!(snap_down.superseded.is_empty());
    assert!(!block_disabled(&yml(dir), "desktop-widgets"));
}

#[test]
fn stage_1_with_unchanged_data_does_not_rewrite_the_state() {
    let scratch = ScratchDir::new("stage1-same");
    let dir = scratch.path();
    fs::create_dir_all(dir.join("data").join("desktop-widgets")).expect("data");
    fs::write(dir.join("data").join("desktop-widgets").join("salt"), "s\n").expect("salt");
    fs::write(dir.join("plugins.yml"), "- id: desktop-widgets\n").expect("yml");

    prepare_before_host_with_specs(dir, &specs(1), 1000);
    assert_eq!(entry(dir)["updatedAt"], json!(1000));
    prepare_before_host_with_specs(dir, &specs(1), 2000);
    assert_eq!(entry(dir)["updatedAt"], json!(1000));

    fs::write(dir.join("data").join("desktop-widgets").join("config.json"), "[1]\n").expect("bad config");
    prepare_before_host_with_specs(dir, &specs(1), 3000);
    assert_eq!(entry(dir)["phase"], json!("stage1-invalid"));
    assert_eq!(entry(dir)["updatedAt"], json!(3000));
}
