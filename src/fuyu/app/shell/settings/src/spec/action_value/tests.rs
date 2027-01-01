use std::sync::Arc;

use app_kit::{Lang, form::{Control, Field}};
use fuyu_api::{Command, Manifest, PluginRuntime, SettingKind as Kind};
use serde_json::json;

use crate::{Entry, plugin_sections, tests::{entry, hosts, setting, words}};

const PAGE: &str = "@lab/page";
const BLUE: &str = "@lab/blue";
const GOLD: &str = "@lab/gold";

fn page() -> Entry {
    entry(PAGE, vec![setting("version", Kind::Text, json!("host"))])
}

fn declaration(id: &str, runtime: PluginRuntime) -> Manifest {
    let mut manifest = Manifest::new(id.into(), "1.0.0".into(), "MIT".into(),
        words("画室", "Studio"), words("示例", "Example"), "box".into());
    manifest.runtime = runtime;
    manifest.settings = vec![setting("version", Kind::Text, json!("v0")), setting("visible", Kind::Toggle, json!(true))];
    manifest.commands.push(Command::new("internal".into(), words("刷新", "Refresh")));
    manifest.settings_blocks.push(serde_json::from_value(json!({
        "id":"refresh","kind":"action","target":PAGE,"title":{"zh":"更新预览","en":"Update preview"},
        "command":"internal","result_from":"version","show_if":{"key":"visible","is":true}
    })).unwrap());
    assert!(manifest.settings_problems().is_empty());
    manifest
}

fn studio(id: &str, runtime: PluginRuntime, value: &str) -> Entry {
    let manifest = declaration(id, runtime);
    Entry::from_manifest(&manifest, Ok([("version".into(), json!(value))].into()), true)
}

fn rows(entries: &[Entry], page: &str, lang: Lang) -> Vec<Field> {
    plugin_sections(entries, lang).into_iter().find(|(id, _)| id == page).unwrap().1.fields
}

fn status(field: &Field) -> &str {
    let Control::Status { text, .. } = &field.control else { panic!("当前值必须是只读状态") };
    assert!(field.default.is_none() && field.go.is_empty() && !field.has(text));
    text
}

#[test]
fn attached_actions_keep_their_own_values_and_names_in_both_languages() {
    for [first, second] in [[PluginRuntime::Rust, PluginRuntime::Node], [PluginRuntime::Node, PluginRuntime::Rust]] {
        let entries = [page(), studio(GOLD, second, "gold0"), studio(BLUE, first, "blue0")];
        for lang in [Lang::Zh, Lang::En] {
            let fields = rows(&entries, PAGE, lang);
            let keys: Vec<&str> = fields.iter().map(|field| field.key.as_ref()).collect();
            assert_eq!(keys, [
                "@lab/page version", "@lab/page other plugins",
                "@lab/blue block refresh", "@lab/blue result refresh",
                "@lab/gold block refresh", "@lab/gold result refresh",
            ]);
            assert_ne!(fields[2].title, fields[4].title);
            assert_ne!(fields[3].title, fields[5].title);
            assert_eq!([status(&fields[3]), status(&fields[5])], ["blue0", "gold0"]);
            for field in [&fields[3], &fields[5]] {
                assert!(field.has(if lang == Lang::Zh { "当前值" } else { "current value" }));
                assert!(field.has(if lang == Lang::Zh { "更新预览" } else { "update preview" }));
                assert!(!field.has("internal"));
            }
            let own = rows(&entries, BLUE, lang);
            assert_eq!(own.len(), 2);
            assert!(matches!(own[0].control, Control::Text { .. }));
        }
    }
}

#[test]
fn sorting_uses_the_source_name_then_id_then_order_and_block_id_for_whole_pairs() {
    let mut many = studio(BLUE, PluginRuntime::Node, "v0");
    for (id, order) in [("z", -1), ("b", 0), ("a", 0)] {
        let mut block = many.values.blocks[0].clone();
        block.id = id.into();
        block.order = order;
        many.values.blocks.push(block);
    }
    let mut earlier = studio(GOLD, PluginRuntime::Rust, "gold0");
    earlier.title = words("画室", "Album");
    let fields = rows(&[many, page(), earlier], PAGE, Lang::En);
    let keys: Vec<&str> = fields.iter().skip(2).map(|field| field.key.as_ref()).collect();
    assert_eq!(keys, [
        "@lab/gold block refresh", "@lab/gold result refresh",
        "@lab/blue block z", "@lab/blue result z",
        "@lab/blue block a", "@lab/blue result a",
        "@lab/blue block b", "@lab/blue result b",
        "@lab/blue block refresh", "@lab/blue result refresh",
    ]);
}

#[test]
fn a_pair_moves_back_together_and_disappears_when_the_action_does() {
    let mut owner = studio(BLUE, PluginRuntime::Node, "v0");
    let fields = rows(std::slice::from_ref(&owner), BLUE, Lang::En);
    let at = fields.iter().position(|field| field.key == "@lab/blue block refresh").unwrap();
    assert!(fields[at].help.contains("unavailable"));
    assert_eq!(status(&fields[at + 1]), "v0");
    owner.values.insert("version".into(), json!("v1"));
    let fields = rows(&[owner.clone(), page()], PAGE, Lang::En);
    assert_eq!(status(fields.last().unwrap()), "v1");
    owner.values.insert("visible".into(), json!(false));
    assert_eq!(rows(&[owner.clone(), page()], PAGE, Lang::En).len(), 1);
    owner.values.insert("visible".into(), json!(true));
    owner.values.blocks.clear();
    assert_eq!(rows(&[owner, page()], PAGE, Lang::En).len(), 1);
}

#[test]
fn reinstalling_the_same_version_cannot_revive_a_value_from_an_expired_owner() {
    let load = |manifest: &Arc<Manifest>, value: &str| {
        Entry::from_manifest(manifest, Ok([("version".into(), json!(value))].into()), true)
    };
    let current = |owner: Entry| {
        rows(&[page(), owner], PAGE, Lang::En).into_iter()
            .filter(|row| row.key == "@lab/blue result refresh")
            .map(|row| status(&row).to_owned()).collect::<Vec<_>>()
    };
    let original = Arc::new(declaration(BLUE, PluginRuntime::Node));
    let old = load(&original, "v0");
    assert_eq!(current(old.clone()), ["v0"]);
    drop(original);
    let replacement = Arc::new(declaration(BLUE, PluginRuntime::Node));
    assert!(current(old).is_empty());
    assert_eq!(current(load(&replacement, "v1")), ["v1"]);
}

#[test]
fn unreadable_ambiguous_or_non_displayable_fields_never_supply_an_attached_value() {
    let owner = studio(BLUE, PluginRuntime::Rust, "v0");
    let absent = |owners: &[Entry]| {
        let mut entries = vec![page()];
        entries.extend_from_slice(owners);
        let fields = rows(&entries, PAGE, Lang::En);
        assert!(!fields.iter().any(|field| field.key == "@lab/blue result refresh"));
    };
    absent(&[owner.clone(), owner.clone()]);
    let mut undeclared = owner.clone();
    undeclared.values.blocks[0].result_from.clear();
    absent(&[undeclared]);
    let mut duplicate = owner.clone();
    duplicate.values.blocks.push(duplicate.values.blocks[0].clone());
    absent(&[duplicate]);
    let mut missing = owner.clone();
    missing.settings.remove(0);
    absent(&[missing]);
    let mut repeated = owner.clone();
    repeated.settings.push(repeated.settings[0].clone());
    absent(&[repeated]);
    let mut failed = owner.clone();
    failed.values.failed = true;
    absent(&[failed]);
    let mut invalid = owner.clone();
    invalid.values.insert("version".into(), json!({"x":1}));
    absent(&[invalid]);
    for kind in [Kind::File, Kind::Folder, Kind::Unknown, Kind::Password] {
        let mut protected = owner.clone();
        protected.settings[0].kind = kind;
        absent(&[protected]);
    }
    let mut records = owner.clone();
    records.settings[0] = hosts();
    records.values.blocks[0].result_from = "hosts".into();
    absent(&[records]);
    let mut shortcut = owner.clone();
    shortcut.settings[0].kind = Kind::Hotkey;
    shortcut.settings[0].extra.insert("command".into(), json!("internal"));
    absent(&[shortcut]);
    for (key, value) in [("hidden", json!(true)), ("secret_id", json!("sample")),
        ("show_if", json!({"key":"visible","is":false})), ("show_if", json!({"key":"missing","is":true}))] {
        let mut hidden = owner.clone();
        hidden.settings[0].extra.insert(key.into(), value);
        absent(&[hidden]);
    }
    let mut elsewhere = owner;
    elsewhere.settings[0].systems = vec![if cfg!(windows) { "macos" } else { "windows" }.into()];
    absent(&[elsewhere]);
}
