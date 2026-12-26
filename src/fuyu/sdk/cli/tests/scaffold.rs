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

    assert_eq!(toml::from_str::<toml::Value>(&written).unwrap()["runtime"].as_str(), Some("rust"));
    let mut package = package;
    package["metadata"]["fuyu"]["runtime"] = json!("node");
    let node = to_toml(&manifest_of(&package).unwrap()).unwrap();
    assert_eq!(toml::from_str::<toml::Value>(&node).unwrap()["runtime"].as_str(), Some("node"));
    package["metadata"]["fuyu"]["runtime"] = json!("python");
    let why = manifest_of(&package).unwrap_err().to_string();
    assert!(why.contains("runtime") && why.contains("python"));

    let mut bad = manifest;
    bad.id = "water".into();
    bad.icon = "missing.svg".into();
    bad.settings.push(bad.settings[0].clone());
    assert_eq!(problems(&bad, &dir).len(), 3);
}

#[test]
fn a_node_package_needs_no_rust_target_and_drops_old_wasm() {
    let dir = scratch("node-package");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::create_dir_all(dir.join("dist")).unwrap();
    std::fs::write(out.join("plugin.wasm"), "old").unwrap();
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("assets/icon.svg"), "<svg/>").unwrap();
    std::fs::write(dir.join("package.json"), r#"{"type":"module"}"#).unwrap();
    std::fs::write(dir.join("dist/host.js"), "export default {}").unwrap();
    std::fs::write(dir.join("Cargo.toml"), r#"
[package]
name = "tea"
version = "1.0.0"
license = "MIT"
[package.metadata.fuyu]
id = "@me/tea"
runtime = "node"
title = { zh = "茶", en = "Tea" }
summary = { zh = "泡茶", en = "Tea timer" }
icon = "assets/icon.svg"
categories = ["tools"]
"#).unwrap();
    let options = fuyu_command::Options { dir, out: Some(out.clone()), ..Default::default() };
    let built = fuyu_command::build(&options).unwrap();
    assert_eq!(built.runtime, fuyu_api::PluginRuntime::Node);
    assert!(!out.join("plugin.wasm").exists());
    assert!(out.join("dist/host.js").is_file());
    assert!(out.join("package.json").is_file());
    assert!(out.join("assets/icon.svg").is_file());
    std::fs::write(out.join("dist/old.js"), "old").unwrap();
    fuyu_command::build(&options).unwrap();
    assert!(!out.join("dist/old.js").exists());
    let text = std::fs::read_to_string(out.join("plugin.toml")).unwrap();
    assert_eq!(toml::from_str::<fuyu_api::Manifest>(&text).unwrap().runtime, built.runtime);
}

#[test]
fn a_condition_that_can_never_work_is_told_before_packing() {
    let dir = scratch("conditions");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("icon.svg"), "<svg/>").unwrap();
    let words = json!({ "zh": "中", "en": "en" });
    let manifest = |show_if: serde_json::Value| {
        let package = json!({
            "name": "water", "version": "1.2.0", "license": "MIT", "repository": null,
            "metadata": { "fuyu": {
                "id": "@me/water", "title": words, "summary": words, "icon": "icon.svg", "categories": ["tools"],
                "settings": [
                    { "key": "sound", "kind": "toggle", "title": words, "default": true },
                    { "key": "goal", "kind": "choice", "title": words, "options": [5, { "value": "x", "zh": "中", "en": "x" }], "default": 5 },
                    { "key": "days", "kind": "weekday", "title": words, "default": [1] },
                    { "key": "loop", "kind": "toggle", "title": words, "default": true, "show_if": { "key": "it" } },
                    { "key": "it", "kind": "toggle", "title": words, "default": true, "show_if": show_if },
                    { "key": "last", "kind": "text", "title": words, "default": "" },
                ],
            } },
        });
        manifest_of(&package).unwrap()
    };
    let good = manifest(json!([{ "key": "sound" }, { "key": "goal", "is": [5.0, "x"] }, { "key": "days", "is": 7 }, { "key": "last", "is": "" }]));
    assert_eq!(problems(&good, &dir), Vec::<String>::new());
    let written = to_toml(&good).unwrap();
    assert_eq!(toml::from_str::<fuyu_api::Manifest>(&written).unwrap(), good);

    let bad = [
        (json!({ "key": "gone" }), "unknown key: gone"),
        (json!({ "key": "it" }), "asks for itself"),
        (json!({ "key": "loop" }), "goes round in a circle"),
        (json!({ "key": "sound", "not": true }), "unknown field not"),
        (json!({ "key": "goal", "is": 6 }), "goal has no such option: 6"),
        (json!({ "key": "sound", "is": "yes" }), "sound can never be \"yes\""),
        (json!({ "key": "days", "is": 8 }), "days can never be 8"),
    ];
    for (show_if, told) in bad {
        let found = problems(&manifest(show_if), &dir);
        assert!(found.iter().any(|one| one.contains("设置 it 的 show_if") && one.contains(told)), "{told}: {found:?}");
    }
}

#[test]
fn manifest_checks_command_opens_links_and_opens_files() {
    let dir = scratch("manifest-opens");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("icon.svg"), "<svg/>").unwrap();
    let package = |commands: serde_json::Value| {
        json!({
            "name": "water", "version": "1.2.0", "license": "MIT", "repository": null,
            "metadata": { "fuyu": {
                "id": "@me/water",
                "title": { "zh": "喝水", "en": "Water" },
                "summary": { "zh": "记喝水", "en": "Count cups" },
                "icon": "icon.svg",
                "categories": ["tools"],
                "commands": commands,
            } },
        })
    };
    let good = manifest_of(&package(json!([{
        "id": "import",
        "title": { "zh": "导入", "en": "Import" },
        "opens_links": ["action/import", "action/other/"],
        "opens_files": [".fuyuaction", ".fuyu-action.json"],
    }]))).unwrap();
    assert_eq!(problems(&good, &dir), Vec::<String>::new());

    let plain = manifest_of(&package(json!([{
        "id": "open",
        "title": { "zh": "开", "en": "Open" },
    }]))).unwrap();
    let written = to_toml(&plain).unwrap();
    assert!(!written.contains("opens_links") && !written.contains("opens_files"), "{written}");

    let bad = manifest_of(&package(json!([{
        "id": "import",
        "title": { "zh": "导入", "en": "Import" },
        "opens_links": ["", "a?b=1", "a#frag", "a b", "/leading"],
        "opens_files": ["", "no-dot", ".", "..", ".a/b"],
    }]))).unwrap();
    let found = problems(&bad, &dir);
    assert_eq!(found.len(), 10, "{found:?}");
    assert_eq!(found.iter().filter(|line| line.contains("opens_links")).count(), 5);
    assert_eq!(found.iter().filter(|line| line.contains("opens_files")).count(), 5);
}
