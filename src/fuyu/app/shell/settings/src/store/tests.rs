use std::collections::{BTreeMap, BTreeSet};

use app_kernel::{Plugin, Source, Status};
use app_kit::{Lang, form::Value as Input};
use fuyu_api::{Manifest, PluginRuntime, Point, PointEntry, SettingKind as Kind, SettingsOptions};
use serde_json::{Value, json};

use super::{check_write, read_entries, settings_pages};
use crate::{spec, tests::{entry, setting, words}};

fn manifest(id: &str) -> Manifest {
    let title = words("同名", "Same title");
    Manifest::new(id.into(), "2.0.0".into(), "MIT".into(), title.clone(), title, "puzzle".into())
}

fn installed(manifest: Manifest) -> Plugin {
    Plugin {
        id: manifest.id.as_str().into(),
        runtime: manifest.runtime,
        version: manifest.version.clone(),
        official: false,
        source: Source::File,
        since: 0,
        manifest: Some(manifest.into()),
        folder: Default::default(),
        status: Status::Off { why: None },
        slowed: false,
    }
}

#[test]
fn a_value_from_an_old_form_must_fit_the_installed_field() {
    let mut old = [entry("@demo/a", vec![setting("limit", Kind::Number, json!(1))])];
    let (id, key, value) = spec::change(&mut old, "@demo/a limit", &Input::Number(8.0)).unwrap();
    let limit = setting("limit", Kind::Number, json!(1)).with_max(Some(4.0));
    let other = setting("limit", Kind::Number, json!(1)).with_max(Some(10.0));
    let mut plugins = [
        installed(manifest("@demo/b").with_runtime(PluginRuntime::Node).with_settings(vec![other])),
        installed(manifest("@demo/a").with_settings(vec![limit])),
    ];
    assert!(check_write(&plugins, &id, &key, value.as_ref()).is_err());
    assert!(check_write(&plugins, "@demo/b", &key, value.as_ref()).is_ok());
    assert!(check_write(&plugins, &id, &key, Some(&json!(4))).is_ok());
    assert!(check_write(&plugins, &id, "removed", None).is_err());
    let (_, _, reset) = spec::change(&mut old, "@demo/a limit", &Input::Number(1.0)).unwrap();
    assert!(reset.is_none());
    assert!(check_write(&plugins, &id, &key, reset.as_ref()).is_ok());
    assert!(check_write(&plugins[..1], &id, &key, None).is_err());
    plugins[1].status = Status::Updating;
    assert!(check_write(&plugins, &id, &key, None).is_err());
    plugins[1].status = Status::Off { why: None };
    plugins[1].version = "1.0.0".into();
    assert!(check_write(&plugins, &id, &key, Some(&json!(3))).is_err());
    plugins[1].manifest = None;
    assert!(check_write(&plugins, &id, &key, None).is_err());
}

#[test]
fn ordinary_writes_cannot_replace_or_clear_credentials_or_unknown_fields() {
    for kind in [Kind::Password, Kind::Unknown, Kind::Toggle] {
        let field = setting("name", kind, Value::Null);
        let plugins = [installed(manifest("@demo/a").with_settings(vec![field]))];
        let error = check_write(&plugins, "@demo/a", "name", Some(&json!("private-input"))).unwrap_err();
        assert!(!error.contains("private-input"));
        if kind != Kind::Toggle {
            assert!(check_write(&plugins, "@demo/a", "name", None).is_err());
        }
    }
}

#[test]
fn dynamic_choices_and_object_lists_keep_their_json_types() {
    let mut multi = setting("choices", Kind::Multi, json!([]));
    multi.extra.insert("options_from".into(), json!("recent"));
    let mut list = setting("rows", Kind::List, json!([]));
    list.extra.insert("id_key".into(), json!("id"));
    list.extra.insert("item_fields".into(), json!([setting("id", Kind::Text, json!(""))]));
    let mut plugins = [installed(manifest("@demo/n").with_runtime(PluginRuntime::Node).with_settings(vec![multi, list]))];
    plugins[0].status = Status::Running;
    let mut entries = read_entries(&plugins, |_| Ok(BTreeMap::new()));
    let query = entries[0].query("choices").unwrap();
    let answer = SettingsOptions { key: "choices".into(), items: vec![json!("a"), json!(2), json!(false)] };
    assert!(entries[0].receive_options(query, answer));
    let picked = Input::Many(vec!["a".into(), "2".into(), "false".into()]);
    let (id, key, value) = spec::change(&mut entries, "@demo/n choices", &picked).unwrap();
    assert_eq!(value, Some(json!(["a", 2, false])));
    assert!(check_write(&plugins, &id, &key, value.as_ref()).is_ok());
    let check = |key: &str, value: Value| check_write(&plugins, "@demo/n", key, Some(&value));
    assert!(check("choices", json!([{"value": "a"}])).is_err());
    assert!(check("rows", json!([{"id": "x"}, {"id": "y"}])).is_ok());
    assert!(check("rows", json!([{"id": "x"}, {"id": "x"}])).is_err());
    assert!(check("rows", json!(["x"])).is_err());
}

#[test]
fn every_path_must_fit_the_current_declaration_and_system() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("one.TXT");
    let missing = dir.path().join("missing.txt");
    let bundle = dir.path().join("Example.app");
    std::fs::write(&file, b"").unwrap();
    std::fs::create_dir(&bundle).unwrap();
    let mut files = setting("files", Kind::File, json!([]));
    files.extra.insert("multiple".into(), json!(true));
    files.extra.insert("must_exist".into(), json!(true));
    files.extra.insert("extensions".into(), json!(["txt"]));
    let plugins = [installed(manifest("@demo/a").with_settings(vec![
        files, setting("file", Kind::File, json!("")), setting("folder", Kind::Folder, json!("")),
    ]))];
    let check = |key: &str, value: Value| check_write(&plugins, "@demo/a", key, Some(&value));
    assert!(check("files", json!([file])).is_ok());
    assert!(check("files", json!(file)).is_err());
    let error = check("files", json!([file, missing])).unwrap_err();
    assert!(!error.contains("missing.txt"));
    assert!(check("file", json!(missing)).is_ok());
    assert!(check("file", json!(dir.path())).is_err());
    assert!(check("folder", json!(file)).is_err());
    assert_eq!(check("file", json!(bundle)).is_ok(), cfg!(target_os = "macos"));
    assert_eq!(check("folder", json!(bundle)).is_ok(), !cfg!(target_os = "macos"));
}

fn check_pages(plugins: &[Plugin], failed: Option<&str>, expected: &[&str]) {
    let mut reads = BTreeSet::new();
    let entries = read_entries(plugins, |id| {
        assert!(reads.insert(id.to_owned()));
        if Some(id) == failed { Err("unreadable".into()) } else { Ok(BTreeMap::new()) }
    });
    let pages = settings_pages(&entries);
    assert_eq!(pages, expected.iter().map(|id| id.to_string()).collect::<BTreeSet<_>>());
    let listed = spec::sections(&entries, Lang::Zh).into_iter().map(|(id, _)| id);
    assert_eq!(pages, listed.collect::<BTreeSet<_>>());
}

#[test]
fn a_mounted_view_has_one_destination_and_failed_reads_keep_the_retry_row() {
    let mut point = PointEntry::new(Point::Settings, "sample".into(), words("预览", "Preview"));
    point.extra.insert("target".into(), json!("@demo/target"));
    let owner = manifest("@demo/owner").with_runtime(PluginRuntime::Node).with_points(vec![point]);
    let plugins = [installed(manifest("@demo/target")), installed(owner), installed(manifest("@demo/empty"))];
    check_pages(&plugins, None, &["@demo/target"]);
    check_pages(&plugins[1..], None, &["@demo/owner"]);
    check_pages(&plugins, Some("@demo/target"), &["@demo/target", "@demo/owner"]);
    check_pages(&plugins, Some("@demo/owner"), &["@demo/owner"]);
}

#[test]
fn blocks_count_but_hidden_fields_and_their_dependents_do_not() {
    let note = serde_json::from_value(json!({"id": "help", "kind": "note", "title": words("提示", "Hint")})).unwrap();
    let mut parent = setting("on", Kind::Toggle, json!(true));
    let other = if cfg!(windows) { "macos" } else { "windows" };
    parent.systems.push(other.into());
    let mut child = setting("dependent", Kind::Text, json!(""));
    child.extra.insert("show_if".into(), json!({"key": "on"}));
    let mut hidden = setting("private", Kind::Toggle, json!(true));
    hidden.extra.insert("hidden".into(), json!(true));
    let plugins = [
        installed(manifest("@demo/note").with_settings_blocks(vec![note])),
        installed(manifest("@demo/hidden").with_settings(vec![parent, child, hidden])),
        installed(manifest("@demo/plain").with_settings(vec![setting("flag", Kind::Toggle, json!(false))])),
    ];
    check_pages(&plugins, None, &["@demo/note", "@demo/plain"]);
}

#[test]
fn a_view_and_its_point_share_the_owner_condition_and_the_point_destination() {
    let mut point = PointEntry::new(Point::Settings, "chart".into(), words("图表", "Chart"));
    point.extra.insert("target".into(), json!("@demo/target"));
    let block = serde_json::from_value(json!({
        "id": "summary", "kind": "view", "view_id": "chart", "show_if": {"key": "on"},
    })).unwrap();
    let owner = manifest("@demo/owner")
        .with_points(vec![point])
        .with_settings_blocks(vec![block])
        .with_settings(vec![setting("on", Kind::Toggle, json!(false))]);
    let plugins = [installed(owner), installed(manifest("@demo/target"))];
    check_pages(&plugins, None, &["@demo/owner"]);
    let entries = read_entries(&plugins, |id| Ok(BTreeMap::from([("on".into(), json!(id == "@demo/owner"))])));
    let pages = settings_pages(&entries);
    assert!(pages.contains("@demo/target"));
    assert!(check_write(&plugins, "@demo/target", "on", Some(&json!(true))).is_err());
}
