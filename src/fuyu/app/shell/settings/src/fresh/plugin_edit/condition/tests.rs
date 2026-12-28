use std::{fs, sync::Arc};

use app_kernel::{Hears, Kernel, Launch, Launching, Options, Patience, Preferences, Runner, Status};
use app_kit::{Lang, form::{Control, Field, Value}};
use fuyu_api::{PluginRuntime, SettingKind as Kind, SettingsOptions};
use serde_json::json;

use super::super::{Owner, Patch};
use super::{Condition, Entry, Error, Json, PluginSnapshot};
use crate::{
    Desk, Source, spec,
    tests::{entry, hanging, lock, setting, source::{Said, Told}},
    window::writes::Writes,
};

const ID: &str = "@demo/conditions";
const FIELDS: &str = r#"
id = "@demo/conditions"
version = "1.0.0"
license = "MIT"
icon = "box"
title = { zh = "条件", en = "Conditions" }
summary = { zh = "保存", en = "Save" }
settings = [
  { key = "on", kind = "toggle", default = true, title = { zh = "开关", en = "On" } },
  { key = "name", kind = "text", default = "", show_if = { key = "on" }, title = { zh = "名字", en = "Name" } },
  { key = "folder", kind = "folder", default = "", disabled_if = { key = "on", is = false }, title = { zh = "目录", en = "Folder" } },
  { key = "layout", kind = "select", default = "auto", options_from = "layouts", depends_on = ["on"], title = { zh = "布局", en = "Layout" } },
  { key = "modes", kind = "multi", default = [], options_from = "modes", depends_on = ["on"], title = { zh = "模式", en = "Modes" } },
  { key = "note", kind = "text", default = "", title = { zh = "备注", en = "Note" } }
]
"#;

struct Off;

impl Runner for Off {
    fn available(&self, _: PluginRuntime) -> bool { true }

    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        panic!("保存静态设置不应启动插件")
    }
}

async fn install(kernel: &Kernel, home: &std::path::Path, runtime: &str) {
    let folder = home.join("sample");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("plugin.toml"), format!("runtime = \"{runtime}\"\n{FIELDS}")).unwrap();
    fs::write(folder.join(if runtime == "rust" { "plugin.wasm" } else { "plugin.mjs" }), b"unused").unwrap();
    kernel.install_local(folder, app_kernel::Source::File, Patience::User, true).await.unwrap();
}

async fn setup(runtime: &str) -> (tempfile::TempDir, Arc<Kernel>, Desk) {
    let home = tempfile::tempdir().unwrap();
    let kernel = Arc::new(Kernel::new(Options {
        home: home.path().join("engine"), runner: Arc::new(Off), tells: Arc::new(|_| {}),
        locale: "zh-CN".into(), utc_offset_min: Box::new(|| 0),
        fallback: Default::default(), limits: Default::default(), runtime: tokio::runtime::Handle::current(),
    }));
    install(&kernel, home.path(), runtime).await;
    let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    desk.ready(kernel.clone());
    (home, kernel, desk)
}

fn open(desk: &dyn Source) -> (Owner, Entry) {
    let mut read = desk.fresh_facts();
    let snapshot = read.snapshots.remove(ID).unwrap().unwrap();
    let owner = Owner::open(&read.facts, ID, snapshot).unwrap();
    (owner, read.facts.entries.into_iter().find(|e| e.plugin == ID).unwrap())
}

fn queued(owner: &Owner, form: &Entry, serial: u64, key: &str, value: Option<Json>) -> Patch {
    let field = form.settings.iter().find(|s| s.key == key).unwrap();
    assert!(form.editable(field));
    Patch {
        session: owner.session.clone(), stopped: owner.stopped.clone(), plugin: form.plugin.clone(), serial,
        condition: Condition::capture(form, field, owner.answered), stored: Ok(value),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn queued_changes_use_successful_receipts_and_stop_at_the_first_blocked_field() {
    for runtime in ["rust", "node"] {
        let (home, kernel, desk) = setup(runtime).await;
        let (owner, form) = open(&desk);
        let queue = |serial, key, value| queued(&owner, &form, serial, key, value);
        let off = queue(1, "on", Some(json!(false)));
        let on = queue(2, "on", None);
        let note = queue(3, "note", Some(json!("saved")));
        let names = [4, 5, 6, 7, 8].map(|n| queue(n, "name", Some(json!(n.to_string()))));
        let close = queue(9, "on", Some(json!(false)));
        let clear = queue(10, "name", None);
        let later = queue(11, "note", Some(json!("blocked")));
        assert!(off.write(&desk).unwrap().is_set("on"));
        assert!(!on.write(&desk).unwrap().is_set("on"));
        note.write(&desk).unwrap();
        for (n, change) in (4..=8).zip(names) {
            assert_eq!(change.write(&desk).unwrap().values()["name"], json!(n.to_string()));
        }
        close.write(&desk).unwrap();
        assert_eq!(clear.write(&desk).unwrap_err(), Error::Conflict);
        assert_eq!(later.write(&desk).unwrap_err(), Error::Conflict);
        let (owner, form) = open(&desk);
        assert_eq!(owner.confirmed.values()["name"], "8");
        assert_eq!(owner.confirmed.values()["note"], "saved");
        queued(&owner, &form, 1, "on", None).write(&desk).unwrap();
        let (owner, form) = open(&desk);
        let close = queued(&owner, &form, 1, "on", Some(json!(false)));
        let folder = queued(&owner, &form, 2, "folder", Some(json!(home.path())));
        close.write(&desk).unwrap();
        assert_eq!(folder.write(&desk).unwrap_err(), Error::Conflict);
        let (owner, _) = open(&desk);
        assert!(!owner.confirmed.is_set("folder"));
        let preset = owner.session.patch(&desk, ID, [("name".into(), json!("preset"))].into(), ["on".into()].into()).unwrap();
        assert!(!preset.is_set("on"));
        assert_eq!(preset.values()["name"], "preset");
        let (owner, form) = open(&desk);
        let close = queued(&owner, &form, 1, "on", Some(json!(false)));
        let edit = queued(&owner, &form, 2, "name", Some(json!("hidden")));
        close.write(&desk).unwrap();
        assert_eq!(edit.write(&desk).unwrap_err(), Error::Conflict);
        let (owner, form) = open(&desk);
        assert_eq!(owner.confirmed.values()["name"], "preset");
        let stale = queued(&owner, &form, 1, "note", Some(json!("old")));
        install(&kernel, home.path(), runtime).await;
        assert_eq!(stale.write(&desk).unwrap_err(), Error::Conflict);
        assert!(matches!(kernel.status(ID), Some(Status::Off { .. })));
        kernel.close().await;
    }
}

#[test]
fn only_a_readable_visible_chain_can_authorize_a_queued_change() {
    let mut form = hanging();
    let other = if cfg!(windows) { "macos" } else { "windows" };
    form.settings.push(setting("elsewhere", Kind::Toggle, json!(true)).with_systems(vec![other.into()]));
    let mut child = setting("child", Kind::Text, json!(""));
    child.extra.insert("show_any".into(), json!([{"key":"volume","is":"60"}, {"key":"elsewhere"}]));
    form.settings.push(child.clone());
    form.values.drafts.insert("sound".into(), json!(false));
    let capture = || Condition::capture(&form, &child, 0).unwrap();
    let start = PluginSnapshot::demo(&form, Default::default()).unwrap();
    let source = Told::default();
    let check = |snapshot: &PluginSnapshot| capture().check(snapshot, &Default::default(), &source, None);
    assert_eq!(check(&start), Ok(()));
    let mut saved = form.clone();
    saved.values.insert("sound".into(), json!(false));
    saved.values.drafts.insert("sound".into(), json!(true));
    let latest = PluginSnapshot::demo(&saved, ["sound".into()].into()).unwrap();
    let patch = Patch {
        session: latest.edits(), stopped: Arc::default(), plugin: form.plugin.clone(), serial: 2,
        condition: Ok(capture()), stored: Ok(Some(json!("queued"))),
    };
    assert_eq!(patch.write(&Told::default()).unwrap_err(), Error::Conflict);
    saved.values.insert("sound".into(), json!("bad"));
    let invalid = PluginSnapshot::demo(&saved, ["sound".into()].into()).unwrap();
    assert_eq!(check(&invalid), Err(Error::ReadFailed));
    saved.settings.retain(|s| s.key != "sound");
    let missing = PluginSnapshot::demo(&saved, Default::default()).unwrap();
    assert_eq!(check(&missing), Err(Error::Conflict));
    let mut removed = form.clone();
    removed.settings.retain(|s| s.key != "child");
    let missing = PluginSnapshot::demo(&removed, Default::default()).unwrap();
    assert_eq!(check(&missing), Err(Error::Conflict));
}

fn offer_layout(form: &mut Entry) {
    form.values.running = true;
    let query = form.query("layout").unwrap();
    assert!(form.receive_options(query, SettingsOptions { key: "layout".into(), items: vec![json!("wide")] }));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_dynamic_answer_expires_on_dependency_changes_even_after_switching_back() {
    let (_home, kernel, desk) = setup("node").await;
    let (owner, mut form) = open(&desk);
    offer_layout(&mut form);
    let off = queued(&owner, &form, 1, "on", Some(json!(false)));
    let on = queued(&owner, &form, 2, "on", None);
    let stale = queued(&owner, &form, 3, "layout", Some(json!("wide")));
    let different = off.write(&desk).unwrap();
    let layout = form.settings.iter().find(|s| s.key == "layout").unwrap();
    let condition = Condition::capture(&form, layout, 0).unwrap();
    assert_eq!(condition.check(&different, &Default::default(), &desk, None), Err(Error::Conflict));
    on.write(&desk).unwrap();
    assert_eq!(stale.write(&desk).unwrap_err(), Error::Conflict);
    let (owner, mut form) = open(&desk);
    assert!(!owner.confirmed.is_set("layout"));
    offer_layout(&mut form);
    let note = queued(&owner, &form, 1, "note", Some(json!("unrelated")));
    let current = queued(&owner, &form, 2, "layout", Some(json!("wide")));
    note.write(&desk).unwrap();
    assert_eq!(current.write(&desk).unwrap().values()["layout"], "wide");
    kernel.close().await;
}

fn offer_modes(form: &mut Entry, items: Vec<Json>) {
    form.values.running = true;
    let query = form.query("modes").unwrap();
    assert!(form.receive_options(query, SettingsOptions { key: "modes".into(), items }));
}

fn modes(current: Json, default: Json, items: Vec<Json>) -> (Told, Owner, Entry) {
    let mut field = setting("modes", Kind::Multi, default);
    field.extra.insert("options_from".into(), json!("modes"));
    field.extra.insert("depends_on".into(), json!(["on"]));
    let mut form = entry(ID, vec![field, setting("on", Kind::Toggle, json!(true)), setting("note", Kind::Text, json!(""))]);
    form.set_current("modes", current);
    offer_modes(&mut form, items);
    let source = Told::default();
    lock(&source.facts).entries.push(form);
    *lock(&source.plugins) = Some(["modes".into()].into());
    let (owner, form) = open(&source);
    (source, owner, form)
}

fn row(form: &Entry) -> Field {
    spec::sections(std::slice::from_ref(form), Lang::Zh).into_iter().flat_map(|(_, section)| section.fields)
        .find(|row| row.key == spec::key(ID, "modes")).unwrap()
}

fn remove(form: &Entry) -> Value {
    let Control::Multi { options, .. } = row(form).control else { panic!() };
    let [action] = options.as_slice() else { panic!() };
    Value::Many(vec![action.id.clone()])
}

fn choose(source: &dyn Source, owner: &Owner, form: &Entry, serial: u64, value: Value) -> Patch {
    let row = row(form);
    let (_, _, stored) = spec::change(&mut [form.clone()], &row.key, &value).unwrap();
    let mut patch = queued(owner, form, serial, "modes", stored);
    patch.condition = patch.condition.and_then(|condition| {
        condition.with_input(&owner.confirmed, &row, &value.into(), &patch.stored, source)
    });
    patch
}

#[test]
fn closing_with_a_reset_then_an_old_removal_only_clears_the_override() {
    let (source, owner, form) = modes(json!(["a", "b"]), json!([]), vec![json!("b"), json!("c")]);
    let reset = choose(&source, &owner, &form, 1, row(&form).default.unwrap());
    let stale = choose(&source, &owner, &form, 2, remove(&form));
    let writes: Writes = Writes::default();
    writes.push(Box::new(move |source| {
        reset.write(source).unwrap();
        Ok(None)
    }));
    writes.push(Box::new(move |source| {
        assert_eq!(stale.write(source).unwrap_err(), Error::Conflict);
        Ok(None)
    }));
    writes.rest(&source);
    assert_eq!(source.take(), [Said::Set(ID.into(), "modes".into(), None)]);
    let (latest, _) = open(&source);
    assert_eq!(latest.confirmed.values()["modes"], json!([]));
    assert!(!latest.confirmed.is_set("modes"));
}

#[test]
fn removing_first_still_allows_reset_and_regular_picks_can_follow_one_another() {
    let (source, owner, form) = modes(json!(["a", "b"]), json!([]), vec![json!("b"), json!("c")]);
    let removal = choose(&source, &owner, &form, 1, remove(&form));
    let reset = choose(&source, &owner, &form, 2, row(&form).default.unwrap());
    let saved = removal.write(&source).unwrap();
    assert_eq!(saved.values()["modes"], json!(["b"]));
    assert!(saved.is_set("modes"));
    let cleared = reset.write(&source).unwrap();
    assert_eq!(cleared.values()["modes"], json!([]));
    assert!(!cleared.is_set("modes"));
    let (owner, form) = open(&source);
    let first = choose(&source, &owner, &form, 1, Value::Many(vec!["b".into()]));
    let second = choose(&source, &owner, &form, 2, Value::Many(vec!["c".into()]));
    first.write(&source).unwrap();
    assert_eq!(second.write(&source).unwrap().values()["modes"], json!(["c"]));
}

#[test]
fn the_original_selection_includes_json_types_and_the_override_bit() {
    let (source, owner, form) = modes(json!(["2", 2, false]), json!([]), vec![json!(false), json!(2)]);
    let note = queued(&owner, &form, 1, "note", Some(json!("other")));
    let removal = choose(&source, &owner, &form, 2, remove(&form));
    let duplicate = choose(&source, &owner, &form, 3, remove(&form));
    note.write(&source).unwrap();
    let saved = removal.write(&source).unwrap();
    assert_eq!(saved.values()["modes"], json!([2, false]));
    assert!(saved.is_set("modes"));
    assert_eq!(duplicate.write(&source).unwrap_err(), Error::Conflict);
    assert_eq!(source.take().len(), 2);

    let (source, owner, form) = modes(json!(["gone"]), json!(["gone"]), vec![]);
    let clear = queued(&owner, &form, 1, "modes", None);
    let stale = choose(&source, &owner, &form, 2, remove(&form));
    assert!(!clear.write(&source).unwrap().is_set("modes"));
    assert_eq!(stale.write(&source).unwrap_err(), Error::Conflict);
    let (owner, form) = open(&source);
    let empty = choose(&source, &owner, &form, 1, remove(&form)).write(&source).unwrap();
    assert_eq!(empty.values()["modes"], json!([]));
    assert!(empty.is_set("modes"));

    let (source, owner, form) = modes(json!(["gone"]), json!([]), vec![]);
    let empty = choose(&source, &owner, &form, 1, remove(&form)).write(&source).unwrap();
    assert_eq!(empty.values()["modes"], json!([]));
    assert!(!empty.is_set("modes"));
}

#[test]
fn a_failed_reset_does_not_let_the_old_removal_run() {
    let (source, owner, form) = modes(json!(["a", "b"]), json!([]), vec![json!("b")]);
    let reset = choose(&source, &owner, &form, 1, row(&form).default.unwrap());
    let stale = choose(&source, &owner, &form, 2, remove(&form));
    let written = lock(&source.plugins).take();
    assert_eq!(reset.write(&source).unwrap_err(), Error::Unavailable);
    *lock(&source.plugins) = written;
    assert_eq!(stale.write(&source).unwrap_err(), Error::Unavailable);
    assert!(source.take().is_empty());
    let (latest, _) = open(&source);
    assert_eq!(latest.confirmed.values()["modes"], json!(["a", "b"]));
    assert!(latest.confirmed.is_set("modes"));
}

#[test]
fn removal_checks_the_full_key_the_keep_list_and_the_outgoing_value() {
    let (source, owner, form) = modes(json!(["a", "b"]), json!([]), vec![json!("b"), json!("c")]);
    let mut twin = form.clone();
    twin.plugin = "@other/conditions".into();
    let other = PluginSnapshot::demo(&twin, ["modes".into()].into()).unwrap();
    lock(&source.facts).entries.push(twin);
    let mut wrong = choose(&source, &owner, &form, 1, remove(&form));
    wrong.session = other.edits();
    wrong.plugin = other.plugin().into();
    assert_eq!(wrong.write(&source).unwrap_err(), Error::Conflict);

    let (owner, form) = open(&source);
    let mut changed = choose(&source, &owner, &form, 1, remove(&form));
    changed.condition.as_mut().unwrap().field.options = vec![json!("a")];
    assert_eq!(changed.write(&source).unwrap_err(), Error::Conflict);

    let (owner, form) = open(&source);
    let mut different = choose(&source, &owner, &form, 1, remove(&form));
    different.stored = Ok(Some(json!(["c"])));
    assert_eq!(different.write(&source).unwrap_err(), Error::Conflict);
    assert!(source.take().is_empty());

    let (source, owner, form) = modes(json!(["a"]), json!([]), vec![]);
    let mut clear = choose(&source, &owner, &form, 1, remove(&form));
    clear.stored = Ok(Some(json!([])));
    assert_eq!(clear.write(&source).unwrap_err(), Error::Conflict);
    assert!(source.take().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_removal_cannot_follow_a_dependency_round_trip_or_a_reinstall() {
    for runtime in ["rust", "node"] {
        let (home, kernel, desk) = setup(runtime).await;
        let (owner, _) = open(&desk);
        owner.session.patch(&desk, ID, [("modes".into(), json!(["a", "b"]))].into(), Default::default()).unwrap();
        let (owner, mut form) = open(&desk);
        offer_modes(&mut form, vec![json!("b")]);
        let off = queued(&owner, &form, 1, "on", Some(json!(false)));
        let on = queued(&owner, &form, 2, "on", None);
        let stale = choose(&desk, &owner, &form, 3, remove(&form));
        off.write(&desk).unwrap();
        on.write(&desk).unwrap();
        assert_eq!(stale.write(&desk).unwrap_err(), Error::Conflict);
        let (owner, mut form) = open(&desk);
        assert_eq!(owner.confirmed.values()["modes"], json!(["a", "b"]));
        offer_modes(&mut form, vec![json!("b")]);
        let current = choose(&desk, &owner, &form, 1, remove(&form));
        let proposed = current.stored.unwrap();
        let check = current.condition.unwrap().before_write(&desk, proposed.as_ref());
        assert_eq!(check(&owner.confirmed, &Default::default()), Ok(()));
        let stale = choose(&desk, &owner, &form, 1, remove(&form));
        install(&kernel, home.path(), runtime).await;
        let check = stale.condition.unwrap().before_write(&desk, stale.stored.unwrap().as_ref());
        assert_eq!(check(&owner.confirmed, &Default::default()), Err(Error::Conflict));
        kernel.close().await;
    }
}
