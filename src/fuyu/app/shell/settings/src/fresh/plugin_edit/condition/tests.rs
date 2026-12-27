use std::{fs, sync::Arc};

use app_kernel::{Hears, Kernel, Launch, Launching, Options, Patience, Preferences, Runner, Status};
use fuyu_api::{PluginRuntime, SettingKind as Kind, SettingsOptions};
use serde_json::json;

use super::super::{Owner, Patch};
use super::{Condition, Entry, Error, Json, PluginSnapshot};
use crate::{Desk, Source, tests::{hanging, setting, source::Told}};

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

fn open(desk: &Desk) -> (Owner, Entry) {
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
    assert_eq!(capture().check(&start, &Default::default()), Ok(()));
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
    assert_eq!(capture().check(&invalid, &Default::default()), Err(Error::ReadFailed));
    saved.settings.retain(|s| s.key != "sound");
    let missing = PluginSnapshot::demo(&saved, Default::default()).unwrap();
    assert_eq!(capture().check(&missing, &Default::default()), Err(Error::Conflict));
    let mut removed = form.clone();
    removed.settings.retain(|s| s.key != "child");
    let missing = PluginSnapshot::demo(&removed, Default::default()).unwrap();
    assert_eq!(capture().check(&missing, &Default::default()), Err(Error::Conflict));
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
    assert_eq!(condition.check(&different, &Default::default()), Err(Error::Conflict));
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
