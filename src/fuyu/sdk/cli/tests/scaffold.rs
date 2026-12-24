use std::path::PathBuf;

use fuyu_command::{Sdk, manifest_of, problems, scaffold, stamp, to_toml};
use serde_json::json;

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    drop(std::fs::remove_dir_all(&dir));
    dir
}

#[test]
fn a_new_plugin_has_its_files_and_is_not_written_over() {
    let dir = scratch("scaffold").join("water-log");
    scaffold(&dir, "me", &Sdk::Version("0.1".into())).unwrap();
    let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("name = \"water-log\"") && cargo.contains("id = \"@me/water-log\"") && cargo.contains("fuyu-plugin = \"0.1\""));
    assert!(std::fs::read_to_string(dir.join("tests/page.rs")).unwrap().contains("use water_log::Counter;"));
    assert_eq!(std::fs::read_to_string(dir.join("GUIDE.md")).unwrap(), include_str!("../../GUIDE.md"));
    assert!(std::fs::read_to_string(dir.join("AGENTS.md")).unwrap().contains("GUIDE.md"));
    assert!(scaffold(&dir, "me", &Sdk::Workspace).is_err());
    assert!(stamp(&dir).0 >= 4);
    assert!(scaffold(&dir.join("Bad Name"), "me", &Sdk::Workspace).is_err());
}

#[test]
fn the_manifest_is_read_back_the_way_it_was_written() {
    let dir = scratch("manifest");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("icon.svg"), "<svg/>").unwrap();
    let package = json!({
        "name": "water", "version": "1.2.0", "license": "MIT", "repository": null,
        "metadata": { "fuyu": {
            "id": "@me/water",
            "title": { "zh": "喝水", "en": "Water" },
            "summary": { "zh": "记喝水", "en": "Count cups" },
            "icon": "icon.svg",
            "categories": ["tools"],
            "cache": ["cache/"],
            "points": [{ "kind": "island.page/v2", "id": "main", "title": { "zh": "喝水", "en": "Water" }, "height": 420 }],
            "settings": [{ "key": "goal", "kind": "choice", "title": { "zh": "目标", "en": "Goal" }, "options": [5, 8], "default": 8 }],
        } },
    });
    let manifest = manifest_of(&package).unwrap();
    assert_eq!(problems(&manifest, &dir), Vec::<String>::new());
    let written = to_toml(&manifest).unwrap();
    assert_eq!(toml::from_str::<fuyu_api::Manifest>(&written).unwrap(), manifest);

    let mut bad = manifest;
    bad.id = "water".into();
    bad.icon = "missing.svg".into();
    bad.settings.push(bad.settings[0].clone());
    bad.open_schemes = vec!["ms-settings".into(), "steam:".into(), "Zoom".into()];
    assert_eq!(problems(&bad, &dir).len(), 5);
}

#[test]
fn what_a_plugin_reaches_for_is_declared_plainly() {
    let dir = scratch("reach");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("icon.svg"), "<svg/>").unwrap();
    let package = json!({ "name": "reach", "version": "0.1.0", "license": "MIT", "metadata": { "fuyu": {
        "id": "@me/reach", "title": { "zh": "连", "en": "Reach" }, "summary": { "zh": "连", "en": "Reach" }, "icon": "icon.svg", "categories": ["system"]
    } } });
    let mut manifest = manifest_of(&package).unwrap();
    assert_eq!(problems(&manifest, &dir), Vec::<String>::new());
    manifest.uses.push("net/v1".into());
    assert_eq!(problems(&manifest, &dir).len(), 1);
    manifest.local_network = true;
    assert_eq!(problems(&manifest, &dir), Vec::<String>::new());
    manifest.local_network = false;
    manifest.hosts = vec!["*".into(), "*.example.com".into(), "api.github.com".into()];
    manifest.folders = vec!["~/Documents/notes".into(), "{config}/Code".into(), "D:/data".into(), "/var/log".into()];
    assert_eq!(problems(&manifest, &dir), Vec::<String>::new());
    manifest.hosts = ["https://a.com", "a.com/path", "a.com:8080", "localhost", "*.", "A.com"].map(String::from).to_vec();
    manifest.databases = ["state.db", "~/../x", "C:\\data\\x.db", "~/", "%APPDATA%/x"].map(String::from).to_vec();
    assert_eq!(problems(&manifest, &dir).len(), 11);
}
