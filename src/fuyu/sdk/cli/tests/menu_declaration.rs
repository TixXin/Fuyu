use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use fuyu_api::Manifest;
use fuyu_command::{docs, manifest_of, problems, to_toml};
use serde_json::{Value, json};

fn example(runtime: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/menu-item").join(runtime)
}

fn rust() -> Value {
    toml::from_str(include_str!("../../examples/menu-item/rust/Cargo.toml")).unwrap()
}

fn node() -> Value {
    serde_json::from_str(include_str!("../../examples/menu-item/node/package.json")).unwrap()
}

fn counter() -> Manifest {
    manifest_of(&rust()["package"]).unwrap()
}

fn project(name: &str, runtime: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("menu-declaration").join(name);
    for file in ["assets/icon.svg", "text/zh.toml", "text/en.toml"] {
        let target = dir.join(file);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(example(runtime).join(file), target).unwrap();
    }
    dir
}

#[test]
fn both_examples_keep_their_default_popup_after_packaging() {
    let mut package = node();
    package["metadata"] = json!({ "fuyu": package["fuyu"] });
    package["metadata"]["fuyu"]["id"] = package["name"].clone();
    for (runtime, manifest, id) in [
        ("rust", counter(), "counter"),
        ("node", manifest_of(&package).unwrap(), "note"),
    ] {
        assert_eq!(problems(&manifest, &example(runtime)), Vec::<String>::new());
        let packed: Manifest = toml::from_str(&to_toml(&manifest).unwrap()).unwrap();
        let open = packed.commands.iter().find(|command| command.id == "open").unwrap();
        assert_eq!(open.extra["view"], id);
        assert_eq!(open.extra["mac_menu_anchor"], id);
        assert!(open.extra["mac_menu_item"]["title"]["en"].is_string());
        assert_eq!(problems(&packed, &example(runtime)), Vec::<String>::new());
    }
}

#[test]
fn both_project_checks_explain_flat_labels_and_boolean_anchors_before_compilation() {
    let break_menu = |command: &mut Value| {
        command["mac_menu_item"] = json!({"zh": "便签", "en": "Note"});
        command["mac_menu_anchor"] = json!(true);
    };
    let rust_dir = project("flat-rust", "rust");
    let mut cargo = rust();
    break_menu(&mut cargo["package"]["metadata"]["fuyu"]["commands"][1]);
    fs::write(rust_dir.join("Cargo.toml"), toml::to_string(&cargo).unwrap()).unwrap();
    let node_dir = project("flat-node", "node");
    let mut package = node();
    break_menu(&mut package["fuyu"]["commands"][0]);
    fs::write(node_dir.join("package.json"), package.to_string()).unwrap();
    for (dir, index) in [(rust_dir, 1), (node_dir, 0)] {
        let output = Command::new(env!("CARGO_BIN_EXE_fuyu"))
            .args(["plugin", "check", "--json"]).arg(dir).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        let messages = report["errors"].as_array().unwrap().iter()
            .map(|issue| issue["message"].as_str().unwrap()).collect::<Vec<_>>().join("\n");
        let title = format!("commands[{index}].mac_menu_item.title");
        for expected in ["open", title.as_str(), "title.zh", "title.en", "mac_menu_anchor", "弹窗", "popup id", "string"] {
            assert!(messages.contains(expected), "{expected}: {report}");
        }
    }
}

#[test]
fn errors_identify_the_menu_field_and_language() {
    let title = json!({"zh": "计数", "en": "Count"});
    for (item, field, why) in [
        (json!(true), "mac_menu_item", "object"),
        (json!({"title": "Count"}), "title", "object"),
        (json!({"title": {"en": "Count"}}), "title.zh", "missing translation"),
        (json!({"title": {"zh": "计数", "en": 1}}), "title.en", "string"),
        (json!({"title": {"zh": "　", "en": "Count"}}), "title.zh", "blank"),
        (json!({"title": {"zh": "计数", "en": "Count\n"}}), "title.en", "control"),
        (json!({"title": {"zh": "一二三四五六七八九十甲乙 ", "en": "Count"}}), "title.zh", "12"),
        (json!({"title": title, "tooltip": null}), "tooltip", "object"),
        (json!({"title": title, "tooltip": {"zh": "查看"}}), "tooltip.en", "missing translation"),
        (json!({"title": title, "icon": {}}), "icon", "string"),
        (json!({"title": title, "mac_menu_anchor": "counter"}), "mac_menu_item.mac_menu_anchor", "misplaced"),
        (json!({"title": title, "unexpected": true}), "unexpected", "unknown"),
    ] {
        let mut manifest = counter();
        manifest.commands[1].extra.insert("mac_menu_item".into(), item);
        let errors = problems(&manifest, &example("rust"));
        assert!(errors.iter().any(|e| e.contains("open") && e.contains(field) && e.contains(why)), "{errors:?}");
    }
    let mut manifest = counter();
    manifest.commands[1].id = "open\tmenu".into();
    let errors = problems(&manifest, &example("rust"));
    assert!(errors.iter().any(|e| e.contains("commands[1].id") && e.contains("control")), "{errors:?}");
}

#[test]
fn anchors_require_one_local_popup_even_across_point_kinds() {
    for id in ["", "counter#two", "missing", "total"] {
        let mut manifest = counter();
        manifest.commands[1].extra.insert("mac_menu_anchor".into(), json!(id));
        let errors = problems(&manifest, &example("rust"));
        assert!(errors.iter().any(|e| e.contains("open") && e.contains("mac_menu_anchor")), "{id}: {errors:?}");
    }
    let mut manifest = counter();
    manifest.points[0].id = "counter".into();
    let errors = problems(&manifest, &example("rust"));
    assert!(errors.iter().any(|e| e.contains("mac_menu_anchor") && e.contains("unique")), "{errors:?}");
    for kind in ["small", "normal", "side", "taskbar"] {
        let mut manifest = counter();
        manifest.points[1].extra.insert("window".into(), json!(kind));
        let errors = problems(&manifest, &example("rust"));
        assert!(errors.iter().any(|e| e.contains("mac_menu_anchor") && e.contains("popup")), "{kind}: {errors:?}");
    }
    let mut manifest = counter();
    manifest.points[1].extra.insert("edge".into(), json!({"side": "top", "thickness": 48}));
    let errors = problems(&manifest, &example("rust"));
    assert!(errors.iter().any(|e| e.contains("mac_menu_anchor") && e.contains("points[1].edge")), "{errors:?}");
}

#[test]
fn optional_fields_dynamic_choices_and_windows_fallback_do_not_block_a_package() {
    let dir = example("rust");
    let mut manifest = counter();
    let command = &mut manifest.commands[1];
    command.extra.remove("view");
    command.extra.remove("mac_menu_anchor");
    command.extra.insert("custom".into(), json!(true));
    command.extra.insert("mac_menu_item".into(), json!({
        "title": {"zh": "一二三四五六七八九十甲乙", "en": "Count", "fr": "Compter"}
    }));
    assert!(problems(&manifest, &dir).is_empty());
    let extra = &mut manifest.commands[1].extra;
    extra.insert("view_setting".into(), json!("target"));
    extra.insert("mac_menu_anchor".into(), json!("counter"));
    extra.insert("mac_menu_item".into(), json!({
        "title": {"zh": "计数", "en": "Count"}, "icon": "unknown",
        "tooltip": {"zh": "", "en": "x".repeat(121), "fr": "Compter"}
    }));
    assert!(problems(&manifest, &dir).is_empty());
    manifest.commands[1].extra.insert("view".into(), json!("total"));
    assert!(problems(&manifest, &dir).is_empty());
    manifest.commands[1].extra.insert("mac_menu_anchor".into(), json!(true));
    manifest.systems = vec!["windows".into()];
    assert!(problems(&manifest, &dir).is_empty());
    manifest.systems.push("macos".into());
    assert!(problems(&manifest, &dir).iter().any(|e| e.contains("mac_menu_anchor")));
}

#[test]
fn explicit_placement_is_explained_without_blocking_normal_dispatch() {
    let dir = project("position", "rust");
    let mut cargo = rust();
    let fields = &mut cargo["package"]["metadata"]["fuyu"];
    fields["commands"][0]["mac_menu_item"] = json!({"title": {"zh": "加一", "en": "Add"}});
    let popup = &mut fields["points"][1];
    popup["at"] = json!("pointer");
    popup["at_setting"] = json!("place");
    popup["x"] = json!(0);
    popup["y"] = json!(42);
    fs::write(dir.join("Cargo.toml"), toml::to_string(&cargo).unwrap()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_fuyu"))
        .args(["plugin", "check"]).arg(dir).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let warnings = String::from_utf8(output.stderr).unwrap();
    for part in ["提醒 / warning", "first valid", "mac_menu_anchor", "points[1].at", "at_setting", "points[1].x", "points[1].y"] {
        assert!(warnings.contains(part), "{part}: {warnings}");
    }
}

#[test]
fn both_help_entries_offer_copyable_rust_and_node_declarations() {
    for topic in ["plugin-window/v1", "island/v1"] {
        let help = docs(Some(topic)).unwrap();
        let mut lines = help.lines().skip_while(|line| *line != "[package.metadata.fuyu]");
        let rust = lines.by_ref().take_while(|line| !line.ends_with("package.json")).collect::<Vec<_>>().join("\n");
        let cargo: Value = toml::from_str(&rust).unwrap();
        let json = lines.take_while(|line| !line.is_empty()).collect::<Vec<_>>().join("\n");
        let package: Value = serde_json::from_str(&json).unwrap();
        for fields in [&cargo["package"]["metadata"]["fuyu"], &package["fuyu"]] {
            let point = &fields["points"][0];
            let command = &fields["commands"][0];
            assert_eq!(point["kind"], "plugin-window/v1");
            assert_eq!(point["window"], "popup");
            assert_eq!(command["view"], point["id"]);
            assert_eq!(command["mac_menu_anchor"], point["id"]);
            for lang in ["zh", "en"] {
                assert!(command["mac_menu_item"]["title"][lang].is_string());
            }
        }
    }
}
