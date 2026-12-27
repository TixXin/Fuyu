use std::collections::{BTreeMap, BTreeSet};

use app_kernel::{Preferences, SettingIssue, SettingsError};
use fuyu_api::{Manifest, PluginRuntime, SettingKind};
use serde_json::{Value, json};

use super::{PluginPatchError, PluginSnapshot, validate, worker};
use crate::{
    Desk, Entry, Source,
    tests::{entry, lock, setting, source::Told, words},
};
use PluginPatchError::{Busy, Conflict, Invalid, InvalidPath, ReadFailed, Unavailable};

const OWNER: &str = "@one/same";
const PAGE: &str = "@two/same";

#[test]
fn a_read_only_source_preserves_full_ids_and_never_calls_the_legacy_setter() {
    let told = Told::default();
    let mut owner = entry(OWNER, vec![
        setting("size", SettingKind::Number, json!(2)),
        setting("name", SettingKind::Text, json!("private-input")),
    ]);
    let mut page = owner.clone();
    page.plugin = PAGE.into();
    page.values.failed = true;
    lock(&told.facts).entries = vec![owner.clone(), page.clone()];
    let source: &dyn Source = &told;
    let batch = source.fresh_facts();
    assert_eq!(batch.facts.entries, [owner.clone(), page.clone()]);
    assert_eq!(batch.snapshots[OWNER].as_ref().unwrap_err(), &Unavailable);
    assert_eq!(batch.snapshots[PAGE].as_ref().unwrap_err(), &ReadFailed);
    assert_eq!(PluginSnapshot::demo(&page, BTreeSet::new()).unwrap_err(), ReadFailed);

    let snapshot = PluginSnapshot::demo(&owner, BTreeSet::new()).unwrap();
    assert!(!format!("{snapshot:?}").contains("private-input"));
    let edits = snapshot.edits();
    owner.values.insert("size".into(), json!(4));
    assert_eq!(snapshot.values()["size"], 2);
    let write = || BTreeMap::from([("size".into(), json!(4))]);
    assert_eq!(edits.patch(source, PAGE, write(), BTreeSet::new()).unwrap_err(), Conflict);
    assert_eq!(edits.patch(source, OWNER, write(), BTreeSet::new()).unwrap_err(), Unavailable);
    assert!(told.take().is_empty());
}

#[test]
fn a_desk_without_a_kernel_keeps_the_home_page_and_refuses_demo_edits() {
    let home = tempfile::tempdir().unwrap();
    let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    let source: &dyn Source = &desk;
    let batch = source.fresh_facts();
    assert_eq!(batch.facts.pages, source.facts().pages);
    assert!(batch.snapshots.is_empty());
    let owner = entry(OWNER, vec![setting("size", SettingKind::Number, json!(2))]);
    let demo = PluginSnapshot::demo(&owner, ["size".into()].into()).unwrap();
    assert!(demo.is_demo());
    assert_eq!(source.patch_plugin(OWNER, &demo, BTreeMap::new(), ["size".into()].into()).unwrap_err(), Unavailable);
}

fn manifest(runtime: PluginRuntime) -> Manifest {
    let same = words("同名", "Same");
    let mut marked = setting("marked", SettingKind::Text, Value::Null);
    marked.extra.insert("secret_id".into(), json!("sample"));
    Manifest::new(OWNER.into(), "1.0.0".into(), "MIT".into(), same.clone(), same, "box".into())
        .with_runtime(runtime)
        .with_settings(vec![
            setting("size", SettingKind::Number, json!(2)).with_max(Some(5.0)),
            setting("file", SettingKind::File, json!("")),
            setting("folder", SettingKind::Folder, json!("")),
            setting("protected", SettingKind::Password, Value::Null),
            marked,
        ])
}

#[test]
fn invalid_batches_do_not_expose_inputs_or_accept_protected_clears() {
    for runtime in [PluginRuntime::Rust, PluginRuntime::Node] {
        let manifest = manifest(runtime);
        let mut owner = Entry::from_manifest(&manifest, Ok(BTreeMap::new()), false);
        owner.values.insert("marked".into(), json!("private-input"));
        let expected = PluginSnapshot::demo(&owner, ["marked".into()].into()).unwrap();
        assert!(!expected.is_set("marked"));
        assert!(!expected.values().contains_key("marked"));
        assert!(!expected.values().contains_key("protected"));
        let check = |key: &str, value: Value, clear: &str| {
            let values = BTreeMap::from([(key.to_owned(), value)]);
            validate(&manifest, &expected, &values, &[clear.to_owned()].into())
        };
        for name in ["protected", "marked"] {
            assert_eq!(check(name, json!("private-input"), "size"), Err(Invalid(SettingIssue::Protected)));
            assert_eq!(check("size", json!(3), name), Err(Invalid(SettingIssue::Protected)));
        }
        assert_eq!(check("size", json!(4), "size"), Err(Invalid(SettingIssue::Overlap)));
        assert_eq!(check("size", json!(6), "file"), Err(Invalid(SettingIssue::InvalidValue)));
        assert_eq!(check("size", json!(4), "lost"), Err(Invalid(SettingIssue::Undeclared)));
        assert_eq!(check("size", json!(2), "file"), Ok(()));
    }
}

#[test]
fn the_patch_validates_paths_while_the_plugin_is_off() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("Demo.app");
    std::fs::create_dir(&bundle).unwrap();
    let manifest = manifest(PluginRuntime::Node);
    let owner = Entry::from_manifest(&manifest, Ok(BTreeMap::new()), false);
    let expected = PluginSnapshot::demo(&owner, BTreeSet::new()).unwrap();
    let check = |key: &str, path: &std::path::Path| {
        let values = BTreeMap::from([(key.to_owned(), json!(path))]);
        validate(&manifest, &expected, &values, &BTreeSet::new())
    };
    assert_eq!(check("file", dir.path()), Err(InvalidPath));
    assert_eq!(check("folder", dir.path()), Ok(()));
    assert_eq!(check("file", &bundle).is_ok(), cfg!(target_os = "macos"));
    assert_eq!(check("folder", &bundle).is_ok(), !cfg!(target_os = "macos"));
}

#[test]
fn the_background_queue_can_call_the_adapter_inside_an_executor() {
    let result = futures::executor::block_on(async { worker(async { SettingsError::Busy }) });
    assert_eq!(result.map(PluginPatchError::from), Ok(Busy));
    let error = SettingsError::Invalid { key: "private-input".into(), reason: SettingIssue::InvalidValue };
    let safe = PluginPatchError::from(error);
    assert!(!format!("{safe:?}").contains("private-input"));
}
