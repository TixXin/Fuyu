use std::collections::{BTreeMap, BTreeSet};

use app_kernel::{Plugin, Source, Status};
use app_kit::{Lang, form::{Control, Field, Value as Input}};
use fuyu_api::{Manifest, PluginRuntime, Point, PointEntry, SettingKind as Kind, SettingsOptions};
use serde_json::{Value, json};

use super::{Art, check_write, read_entries, settings_pages};
use crate::{Entry, Source as SettingsSource, spec, tests::{entry, setting, source::{Said, Told}, words}};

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
    let mut entries = read_entries(&plugins, &Art::default(), |_| Ok(BTreeMap::new()));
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

fn layouts(runtime: PluginRuntime, kind: Kind, default: Value, current: Value) -> Entry {
    let mut layout = setting("layout", kind, default);
    layout.extra.insert("options_from".into(), json!("layouts"));
    layout.extra.insert("depends_on".into(), json!(["screen"]));
    layout.extra.insert("disabled_if".into(), json!({"key": "locked"}));
    let fields = vec![layout, setting("screen", Kind::Text, json!("A")), setting("locked", Kind::Toggle, json!(false))];
    let mut plugin = installed(manifest("@demo/screens").with_runtime(runtime).with_settings(fields));
    plugin.status = Status::Running;
    read_entries(&[plugin], &Art::default(), |_| Ok(BTreeMap::from([("layout".into(), current.clone())]))).pop().unwrap()
}

fn answer(entry: &mut Entry, items: Vec<Value>) -> bool {
    let query = entry.query("layout").unwrap();
    entry.receive_options(query, SettingsOptions { key: "layout".into(), items })
}

fn rows(entry: &Entry, lang: Lang) -> Vec<Field> {
    spec::sections(std::slice::from_ref(entry), lang).pop().unwrap().1.fields
}

fn submit(entry: &mut Entry, store: &Told, input: Input) {
    if let Some((plugin, key, value)) = spec::change(std::slice::from_mut(entry), "@demo/screens layout", &input) {
        store.set(&plugin, &key, value).unwrap();
    }
}

fn wrote(value: Option<Value>) -> Said {
    Said::Set("@demo/screens".into(), "layout".into(), value)
}

#[test]
fn switching_screens_only_offers_the_answer_and_reset_is_separate() {
    for (runtime, kind) in [(PluginRuntime::Rust, Kind::Choice), (PluginRuntime::Node, Kind::Select)] {
        let mut page = layouts(runtime, kind, json!("auto"), json!("wide"));
        let store = Told::default();
        assert!(answer(&mut page, vec![json!("wide"), json!("other")]));
        let old = page.query("layout").unwrap();
        spec::change(std::slice::from_mut(&mut page), "@demo/screens screen", &Input::Text("B".into())).unwrap();
        assert!(!page.receive_options(old, SettingsOptions { key: "layout".into(), items: vec![json!("other")] }));
        assert!(!rows(&page, Lang::En)[0].blocked.is_empty());
        submit(&mut page, &store, Input::Text("other".into()));
        let items = vec![json!({"value": 2, "zh": "竖屏", "en": "Portrait"}),
            json!({"value": false, "zh": "竖屏", "en": "Portrait"})];
        assert!(answer(&mut page, items.clone()));
        assert_eq!(page.settings[0].options, items);
        assert!(page.settings[0].accepts(&json!("auto")));
        let fields = rows(&page, Lang::Zh);
        let (Control::Choice { options, value, .. } | Control::Select { options, value, .. }) = &fields[0].control else { panic!() };
        assert_eq!(value, "wide");
        assert!(matches!(&fields[1].control, Control::Status { text, .. } if text.contains("wide")));
        assert_eq!(options.len(), 2);
        assert_ne!(options[0].label, options[1].label);
        for input in [Input::Text("auto".into()), Input::Text("wide".into()), Input::Flag(true), Input::Number(3.0)] {
            assert!(spec::stored(&page.settings[0], &input).is_none());
            submit(&mut page, &store, input);
        }
        assert_eq!(page.values["layout"], "wide");
        assert!(store.take().is_empty());
        submit(&mut page, &store, Input::Text(options[0].id.clone()));
        submit(&mut page, &store, Input::Text("wide".into()));
        assert_eq!(store.take(), [wrote(Some(json!(2)))]);
        assert!(answer(&mut page, vec![]));
        submit(&mut page, &store, Input::Text(options[1].id.clone()));
        assert_eq!(page.values["layout"], json!(2));
        assert!(store.take().is_empty());
        let reset = rows(&page, Lang::En)[0].default.clone().unwrap();
        assert_eq!(spec::stored(&page.settings[0], &reset), Some(json!("auto")));
        submit(&mut page, &store, reset);
        assert_eq!(page.values["layout"], "auto");
        assert_eq!(store.take(), [wrote(None)]);
        assert!(!rows(&page, Lang::En)[0].blocked.is_empty());
    }
}

#[test]
fn removing_unavailable_choices_keeps_live_values_and_does_not_offer_them_again() {
    for searchable in [false, true] {
        let original = json!(["wide", false, 2, "2"]);
        let mut page = layouts(PluginRuntime::Node, Kind::Multi, json!(["auto"]), original.clone());
        page.settings[0].extra.insert("searchable".into(), json!(searchable));
        let store = Told::default();
        assert!(answer(&mut page, vec![json!(2), json!("portrait"), json!(false)]));
        let fields = rows(&page, Lang::En);
        let Control::Multi { options, .. } = &fields[0].control else { panic!() };
        assert_eq!(options.len(), 1);
        assert!(options[0].label.contains("Remove"));
        let previous = fields[0].control.value().unwrap();
        let remove = Input::Many(vec![options[0].id.clone()]);
        submit(&mut page, &store, Input::Many(vec!["portrait".into()]));
        assert!(store.take().is_empty());
        assert_eq!(page.values["layout"], original);
        assert_eq!(spec::stored(&page.settings[0], &remove), Some(json!([false, 2])));
        submit(&mut page, &store, remove.clone());
        assert_eq!(store.take(), [wrote(Some(json!([false, 2])))]);
        let fields = rows(&page, Lang::Zh);
        let (Control::Multi { options, .. } | Control::SearchMulti { options, .. }) = &fields[0].control else { panic!() };
        assert_eq!(options.len(), 3);
        submit(&mut page, &store, Input::Many(vec!["false".into(), "2".into(), "portrait".into()]));
        submit(&mut page, &store, remove);
        submit(&mut page, &store, previous);
        for id in ["wide", "auto"] {
            let input = Input::Many(vec!["portrait".into(), id.into()]);
            assert!(spec::stored(&page.settings[0], &input).is_none());
            submit(&mut page, &store, input);
        }
        assert_eq!(store.take(), [wrote(Some(json!([false, 2, "portrait"])))]);
        submit(&mut page, &store, fields[0].default.clone().unwrap());
        assert_eq!(store.take(), [wrote(None)]);
        assert_eq!(page.values["layout"], json!(["auto"]));
        assert!(answer(&mut page, vec![]));
        let fields = rows(&page, Lang::En);
        let Control::Multi { options, .. } = &fields[0].control else { panic!() };
        submit(&mut page, &store, Input::Many(vec![options[0].id.clone()]));
        assert_eq!(store.take(), [wrote(Some(json!([])))]);
    }
}

#[test]
fn read_only_and_failed_refresh_keep_the_value_and_a_round_trip_requires_a_fresh_answer() {
    let mut page = layouts(PluginRuntime::Rust, Kind::Select, json!("auto"), json!("saved"));
    let store = Told::default();
    let full: Vec<_> = (0..1024).map(Value::from).collect();
    assert!(answer(&mut page, full.clone()));
    assert!(!answer(&mut page, vec![json!(1), json!("1")]));
    assert_eq!(page.settings[0].options, full);
    assert_eq!(spec::stored(&page.settings[0], &Input::Text("1023".into())), Some(json!(1023)));
    page.values.insert("locked".into(), json!(true));
    assert!(!rows(&page, Lang::En)[0].blocked.is_empty());
    submit(&mut page, &store, Input::Text("1023".into()));
    page.values.insert("locked".into(), json!(false));
    page.values.running = false;
    assert!(matches!(&rows(&page, Lang::Zh)[1].control, Control::Status { text, .. } if text.contains("saved")));
    submit(&mut page, &store, Input::Text("1023".into()));
    page.values.running = true;
    for screen in ["B", "A"] {
        spec::change(std::slice::from_mut(&mut page), "@demo/screens screen", &Input::Text(screen.into())).unwrap();
        submit(&mut page, &store, Input::Text("1023".into()));
    }
    assert_eq!(page.values["layout"], "saved");
    assert!(store.take().is_empty());
    assert!(answer(&mut page, vec![json!(false)]));
    submit(&mut page, &store, Input::Text("false".into()));
    assert_eq!(store.take(), [wrote(Some(json!(false)))]);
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
    let entries = read_entries(plugins, &Art::default(), |id| {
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
    let entries = read_entries(&plugins, &Art::default(), |id| Ok(BTreeMap::from([("on".into(), json!(id == "@demo/owner"))])));
    let pages = settings_pages(&entries);
    assert!(pages.contains("@demo/target"));
    assert!(check_write(&plugins, "@demo/target", "on", Some(&json!(true))).is_err());
}
