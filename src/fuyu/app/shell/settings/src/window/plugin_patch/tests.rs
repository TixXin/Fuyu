use std::fs;

use app_kernel::{Hears, Launch, Launching, Options, Patience, Runner, Source};
use app_kit::{Spec, Theme, form::{Control, FormEvent, FormTyped, RecordEdit, Value}, install};
use fuyu_api::{PluginRuntime, SettingsOptions};
use gpui::{Task, TestAppContext};
use serde_json::json;

use super::{edits::Input, *};
use crate::{
    Target,
    tests::{entry, lock, setting, source::{Told, facts}},
    window::writes::{WindowWrites, Work},
};

mod lists;
mod reset;

const ID: &str = "@demo/forms";

fn apply(entry: &mut Entry, input: &Input, changes: &mut Edits) -> Result<(), Issue> {
    changes.extend(edits::apply(entry, std::slice::from_ref(input))?);
    Ok(())
}

const FIELDS: &str = r#"
id = "@demo/forms"
version = "1.0.0"
license = "MIT"
icon = "icon.svg"
title = { zh = "表单", en = "Forms" }
summary = { zh = "示例", en = "Sample" }
settings = [
  { key = "limit", kind = "number", default = 1, title = { zh = "限制", en = "Limit" } },
  { key = "items", kind = "list", id_key = "uid", unique_by = "short", sortable = true, disabled_if = { key = "limit", is = 2 }, title = { zh = "项目", en = "Items" }, default = [
    { uid = "a", short = "A", mark = "kept", on = true }, { uid = "b", short = "B", on = true }
  ], item_fields = [
    { key = "uid", kind = "text", title = { zh = "编号", en = "ID" } },
    { key = "on", kind = "toggle", default = true, title = { zh = "启用", en = "Enabled" } },
    { key = "short", kind = "text", default = "", disabled_if = { key = "on", is = false }, title = { zh = "简称", en = "Short name" } },
    { key = "mark", kind = "text", default = "", show_if = { key = "on" }, title = { zh = "标记", en = "Mark" } },
    { key = "fee", kind = "number", default = 1, disabled_if = { key = "rate", is = 2 }, title = { zh = "费用", en = "Fee" } },
    { key = "rate", kind = "number", default = 1, title = { zh = "档位", en = "Rate" } },
    { key = "score", kind = "number", default = 1, show_if = { key = "rate", is = [1, 3] }, title = { zh = "分数", en = "Score" } }
  ] },
  { key = "title", kind = "text", default = "old", title = { zh = "标题", en = "Title" } },
  { key = "sound", kind = "toggle", default = true, title = { zh = "声音", en = "Sound" } },
  { key = "file", kind = "file", default = "", must_exist = true, title = { zh = "文件", en = "File" } },
  { key = "tags", kind = "multi", default = [], options = [1, 2], title = { zh = "标签", en = "Tags" } },
  { key = "modes", kind = "multi", default = ["A", "B"], options_from = "modes", title = { zh = "模式", en = "Modes" } },
  { key = "rows", kind = "list", default = [], id_key = "id", unique_by = "name", title = { zh = "行", en = "Rows" }, item_fields = [
    { key = "id", kind = "text", title = { zh = "编号", en = "ID" } },
    { key = "name", kind = "text", title = { zh = "名称", en = "Name" } }
  ] }
]
"#;

struct Off;

impl Runner for Off {
    fn available(&self, _: PluginRuntime) -> bool { true }

    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        panic!("停用的插件不能被设置窗唤醒")
    }
}

struct Example {
    kernel: Arc<Kernel>,
    home: tempfile::TempDir,
}

impl Example {
    async fn new(runtime: &str) -> Self {
        Self::with_runner(runtime, Arc::new(Off), Arc::new(|_| {})).await
    }

    async fn with_runner(runtime: &str, runner: Arc<dyn Runner>, tells: app_kernel::Tells) -> Self {
        let home = tempfile::tempdir().unwrap();
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("engine"),
            runner,
            tells,
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Default::default(),
            runtime: tokio::runtime::Handle::current(),
        }));
        let example = Self { kernel, home };
        example.install(runtime).await;
        example
    }

    async fn install(&self, runtime: &str) {
        self.install_fields(runtime, FIELDS).await;
    }

    async fn install_fields(&self, runtime: &str, fields: &str) {
        let folder = self.home.path().join("sample");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("plugin.toml"), format!("runtime = \"{runtime}\"\n{fields}")).unwrap();
        let code = if runtime == "rust" { "plugin.wasm" } else { "plugin.mjs" };
        fs::write(folder.join(code), b"unused").unwrap();
        self.kernel.install_local(folder, Source::File, Patience::User, true).await.unwrap();
    }

    async fn open(&self) -> (Forms, Entry) {
        let mut known = facts();
        let forms = read(&mut known, Some(self.kernel.clone())).await;
        assert_eq!(known.entries.len(), 1);
        let entry = known.entries.pop().unwrap();
        assert_eq!(entry.plugin, ID);
        assert!(!entry.values.failed);
        assert!(!entry.values.running);
        (forms, entry)
    }

    async fn snapshot(&self) -> SettingsSnapshot {
        self.kernel.settings_snapshot(ID).await.unwrap()
    }
}

fn change(name: &str, value: Json) -> Edits {
    [(name.to_owned(), Some(value))].into()
}

fn field(name: &str, value: Value) -> Input {
    Input::Field(spec::key(ID, name), value)
}

fn removal(shown: &mut Entry, items: Vec<Json>) -> Value {
    let query = shown.query("modes").unwrap();
    assert!(shown.receive_options(query, SettingsOptions { key: "modes".into(), items }));
    let fields = spec::sections(std::slice::from_ref(shown), Lang::Zh).pop().unwrap().1.fields;
    let row = fields.iter().find(|row| row.key == spec::key(ID, "modes")).unwrap();
    assert!(row.blocked.is_empty());
    let Control::Multi { options, .. } = &row.control else { panic!() };
    let [remove] = options.as_slice() else { panic!() };
    Value::Many(vec![remove.id.clone()])
}

#[test]
fn removal_requires_the_current_selection_and_a_ready_query() {
    let mut modes = setting("modes", SettingKind::Multi, json!([]));
    modes.extra.insert("options_from".into(), json!("recent"));
    modes.extra.insert("depends_on".into(), json!(["screen"]));
    modes.extra.insert("disabled_if".into(), json!({"key": "locked"}));
    let mut shown = entry(ID, vec![
        modes,
        setting("screen", SettingKind::Text, json!("A")),
        setting("locked", SettingKind::Toggle, json!(false)),
    ]);
    shown.values.running = true;
    shown.set_current("modes", json!(["gone", false, "2", 2]));
    let choices = vec![json!(2), json!("C"), json!(false)];
    let old = field("modes", removal(&mut shown, choices.clone()));
    let mut edits = Edits::new();
    shown.set_current("locked", json!(true));
    assert!(apply(&mut shown, &old, &mut edits).is_err());
    shown.set_current("locked", json!(false));
    for screen in ["B", "A"] {
        shown.set_current("screen", json!(screen));
        assert!(apply(&mut shown, &old, &mut edits).is_err());
    }
    assert!(edits.is_empty());
    shown.set_current("modes", json!(["gone", false, "C", "2", 2]));
    let before_refresh = field("modes", removal(&mut shown, vec![json!(2), json!(false)]));
    let current = field("modes", removal(&mut shown, choices));
    let plain = field("modes", Value::Many(vec!["false".into(), "C".into(), "2".into()]));
    for input in [&old, &before_refresh, &plain] {
        assert!(apply(&mut shown, input, &mut edits).is_ok());
        assert_eq!(shown.values["modes"], json!(["gone", false, "C", "2", 2]));
        assert!(edits.is_empty());
    }
    assert!(apply(&mut shown, &current, &mut edits).is_ok());
    assert_eq!(edits, change("modes", json!([false, "C", 2])));
    let empty = field("modes", Value::Many(vec![]));
    assert!(apply(&mut shown, &empty, &mut edits).is_ok());
    assert_eq!(edits, change("modes", json!([])));
    edits.clear();
    shown.set_current("modes", json!(["gone"]));
    let stale = removal(&mut shown, vec![]);
    shown.set_current("modes", json!(["later"]));
    assert!(spec::change(std::slice::from_mut(&mut shown), &spec::key(ID, "modes"), &stale).is_none());
    assert!(apply(&mut shown, &field("modes", stale), &mut edits).is_ok());
    assert_eq!(shown.values["modes"], json!(["later"]));
    assert!(edits.is_empty());
    let last = field("modes", removal(&mut shown, vec![]));
    assert!(apply(&mut shown, &last, &mut edits).is_ok());
    assert_eq!(edits, change("modes", json!([])));
}

#[tokio::test]
async fn reinstall_with_the_same_id_and_version_rejects_old_edits_and_late_pickers() {
    for runtime in ["rust", "node"] {
        let example = Example::new(runtime).await;
        let (mut a, _) = example.open().await;
        let picker = a.stamp(ID).unwrap();
        let text = a.owners.get_mut(ID).unwrap().queue(change("title", json!("typed")));
        let toggle = a.owners.get_mut(ID).unwrap().queue(change("sound", json!(false)));
        example.install(runtime).await;
        let (b, _) = example.open().await;
        assert!(!b.current(&picker));
        assert!(!picker.installed(&example.kernel));
        assert!(!text.save(Some(example.kernel.clone())).await.saved());
        assert!(!toggle.save(Some(example.kernel.clone())).await.saved());
        let saved = example.snapshot().await;
        assert!(!saved.is_set("title") && !saved.is_set("sound"));
        example.kernel.close().await;
    }
}

#[tokio::test]
async fn two_forms_do_not_share_a_ticket_or_overwrite_an_external_edit() {
    let example = Example::new("node").await;
    let (mut a, _) = example.open().await;
    let (mut b, _) = example.open().await;
    let picker = a.stamp(ID).unwrap();
    assert!(!b.current(&picker));
    let first = a.owners.get_mut(ID).unwrap().queue(change("title", json!("a")));
    let second = b.owners.get_mut(ID).unwrap().queue(change("sound", json!(false)));
    let (left, right) = tokio::join!(
        first.save(Some(example.kernel.clone())),
        second.save(Some(example.kernel.clone())),
    );
    assert_ne!(left.saved(), right.saved());
    let saved = example.snapshot().await;
    assert_eq!(saved.is_set("title"), left.saved());
    assert_eq!(saved.is_set("sound"), right.saved());
    let (mut reopened, _) = example.open().await;
    assert!(!reopened.current(&picker));
    let next = reopened.owners.get_mut(ID).unwrap().queue(change("title", json!("later")));
    example.kernel.patch_settings(ID, &saved, [("tags".into(), json!([2]))].into(), BTreeSet::new()).await.unwrap();
    assert!(!next.save(Some(example.kernel.clone())).await.saved());
    assert_eq!(example.snapshot().await.values()["tags"], json!([2]));
    example.kernel.close().await;
}

#[tokio::test]
async fn close_drains_the_queue_in_order_and_only_explicit_resets_remove_values() {
    let example = Example::new("rust").await;
    let (mut forms, mut shown) = example.open().await;
    let owner = forms.owners.get_mut(ID).unwrap();
    let writes = WindowWrites::default();
    writes.connect(example.kernel.clone());
    let mut first = change("sound", json!(false));
    first.insert("rows".into(), Some(json!([{"id":"a","name":"first"}])));
    first.insert("file".into(), Some(json!(example.home.path().join("sample/plugin.toml"))));
    writes.push(Work::Plugin(owner.queue(first)));
    let mut edits = Edits::new();
    owner.project(&mut shown);
    for input in [
        field("sound", Value::Flag(true)),
        field("tags", Value::Many(vec!["2".into(), "1".into()])),
        Input::Row(spec::key(ID, "rows"), RecordEdit::Reset),
        Input::Clear(spec::key(ID, "file")),
    ] {
        assert!(apply(&mut shown, &input, &mut edits).is_ok());
    }
    writes.push(Work::Plugin(owner.queue(edits)));
    let source = Told::default();
    writes.finish(&source).await;
    assert!(source.take().is_empty());
    let saved = example.snapshot().await;
    assert!(saved.is_set("sound"));
    assert_eq!(saved.values()["sound"], json!(true));
    assert_eq!(saved.values()["tags"], json!([2, 1]));
    assert!(!saved.is_set("rows"));
    assert!(!saved.is_set("title") && !saved.is_set("file"));
    assert!(matches!(example.kernel.status(ID), Some(Status::Off { .. })));
    example.kernel.close().await;
}

#[tokio::test]
async fn busy_or_invalid_path_does_not_rebase_the_dependent_change() {
    let example = Example::new("node").await;
    for busy in [true, false] {
        let (mut forms, _) = example.open().await;
        let owner = forms.owners.get_mut(ID).unwrap();
        let first = owner.queue(if busy {
            change("title", json!("pending"))
        } else {
            change("file", json!(example.home.path()))
        });
        let second = owner.queue(change("sound", json!(false)));
        let held = if busy { example.kernel.prepare_backup().await.unwrap() } else { None };
        assert_eq!(held.is_some(), busy);
        assert!(!first.save(Some(example.kernel.clone())).await.saved());
        drop(held);
        assert!(!second.save(Some(example.kernel.clone())).await.saved());
        let saved = example.snapshot().await;
        assert!(!saved.is_set("sound") && !saved.is_set("title") && !saved.is_set("file"));
    }
    example.kernel.close().await;
}

#[tokio::test]
async fn unfinished_record_edits_remain_local_and_cells_commit_together() {
    let example = Example::new("rust").await;
    let rows = json!([{"id":"a","name":"One"},{"id":"b","name":"Two"}]);
    example.kernel.patch_settings(ID, &example.snapshot().await, [("rows".into(), rows.clone())].into(), BTreeSet::new()).await.unwrap();
    let (mut forms, mut shown) = example.open().await;
    assert_eq!(shown.values["rows"], rows);
    let mut edits = Edits::new();
    let edit = |id: &'static str, name: &'static str| Input::Row(spec::key(ID, "rows"), RecordEdit::Cell {
        id: id.into(), column: "name".into(), value: Value::Text(name.into()),
    });
    assert!(apply(&mut shown, &edit("a", "Two"), &mut edits).is_ok());
    assert!(edits.is_empty());
    assert_eq!(shown.values["rows"], rows);
    assert!(apply(&mut shown, &edit("b", "One"), &mut edits).is_ok());
    assert!(shown.values.drafts.is_empty());
    let patch = forms.owners.get_mut(ID).unwrap().queue(edits);
    assert!(patch.save(Some(example.kernel.clone())).await.saved());
    assert_eq!(example.snapshot().await.values()["rows"], json!([{"id":"a","name":"Two"},{"id":"b","name":"One"}]));
    example.kernel.close().await;
}

#[test]
fn only_the_editable_owner_can_change_a_field() {
    let mut hidden = setting("hidden", SettingKind::Toggle, json!(false));
    hidden.extra.insert("hidden".into(), json!(true));
    let mut marked = setting("marked", SettingKind::Text, Json::Null);
    marked.extra.insert("secret_id".into(), json!("example"));
    let mut shown = entry(ID, vec![hidden, marked, setting("sound", SettingKind::Toggle, json!(true))]);
    let mut edits = Edits::new();
    for input in [
        field("hidden", Value::Flag(true)),
        field("marked", Value::Text("ignored".into())),
        Input::Field("@demo/host sound".into(), Value::Flag(false)),
        Input::Clear(spec::key(ID, "sound")),
        Input::Reset(spec::key(ID, "hidden")),
        Input::Reset(spec::key(ID, "marked")),
        Input::Reset("@demo/host sound".into()),
    ] {
        assert!(apply(&mut shown, &input, &mut edits).is_err());
    }
    assert!(edits.is_empty());
}

#[gpui::test]
fn a_window_without_a_kernel_never_calls_the_legacy_setter(cx: &mut TestAppContext) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let source = Arc::new(Told::default());
    *lock(&source.facts) = facts();
    let given = source.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        SettingsWindow::new(given, Target::Plugin("first".into()), window, cx)
    });
    cx.run_until_parked();
    cx.update(|window, cx| view.update(cx, |view, cx| {
        view.change("first sound", &Value::Flag(false), window, cx);
        assert!(view.problem.is_some());
        assert_eq!(view.facts.entries[0].values["sound"], json!(true));
    }));
    cx.run_until_parked();
    assert!(source.take().is_empty());
}

#[gpui::test]
async fn replaying_a_removal_cannot_overwrite_pending_or_saved_picks_on_close(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    for kind in ["rust", "node"] {
        let example = runtime.spawn(Example::new(kind)).await.unwrap();
        let source = Arc::new(Told::default());
        let given = source.clone();
        let kernel = example.kernel.clone();
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut view = SettingsWindow::new(given, Target::Plugin(ID.into()), window, cx);
            view.connect_plugin_pages(kernel, |_, _, _, _, _, _| None, window, cx);
            view
        });
        cx.update(|_, cx| view.update(cx, |view, _| std::mem::replace(&mut view.queue, Task::ready(())))).await;
        let key = spec::key(ID, "modes");
        let (event, queue) = cx.update(|window, cx| view.update(cx, |view, cx| {
            let entry = &mut view.facts.entries[0];
            entry.values.running = true;
            let value = removal(entry, vec![json!("B"), json!("C")]);
            let event = FormEvent::Change { key: key.clone(), value };
            let form = view.form.clone();
            let before = view.changes;
            view.rebuild(window, cx);
            assert_eq!(view.changes, before);
            view.hear(&form, &event, window, cx);
            view.hear(&form, &event, window, cx);
            assert_eq!(view.changes, before + 1);
            assert_eq!(view.editable_plugin_field(&key).unwrap().1, json!(["B"]));
            view.change(&key, &Value::Many(vec!["B".into(), "C".into()]), window, cx);
            view.hear(&form, &event, window, cx);
            assert_eq!(view.changes, before + 2);
            assert_eq!(view.editable_plugin_field(&key).unwrap().1, json!(["B", "C"]));
            (event, std::mem::replace(&mut view.queue, Task::ready(())))
        }));
        queue.await;
        assert_eq!(example.snapshot().await.values()["modes"], json!(["B", "C"]));
        let (rest, queue) = cx.update(|window, cx| view.update(cx, |view, cx| {
            let before = view.changes;
            let form = view.form.clone();
            view.hear(&form, &event, window, cx);
            assert_eq!(view.changes, before);
            let pick = Value::Many(vec!["C".into()]);
            view.change(&key, &pick, window, cx);
            view.change(&key, &pick, window, cx);
            view.hear(&form, &event, window, cx);
            assert_eq!(view.changes, before + 1);
            let stamp = view.forms.stamp(ID).unwrap();
            let rest = view.rest();
            assert!(view.forms.current(&stamp));
            window.remove_window();
            (rest, std::mem::replace(&mut view.queue, Task::ready(())))
        }));
        runtime.spawn(rest).await.unwrap();
        queue.await;
        assert_eq!(example.snapshot().await.values()["modes"], json!(["C"]));
        assert!(source.take().is_empty());
        example.kernel.close().await;
    }
}

#[gpui::test]
async fn reloading_retires_half_typed_text_and_close_flushes_only_the_new_draft(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    let example = runtime.spawn(Example::new("node")).await.unwrap();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let source = Arc::new(Told::default());
    let given = source.clone();
    let kernel = example.kernel.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = SettingsWindow::new(given, Target::Plugin(ID.into()), window, cx);
        view.connect_plugin_pages(kernel, |_, _, _, _, _, _| None, window, cx);
        view
    });
    cx.update(|_, cx| view.update(cx, |view, _| std::mem::replace(&mut view.queue, Task::ready(())))).await;
    let key = spec::key(ID, "title");
    let typed = |text: &'static str| FormTyped { key: key.clone(), value: Some(Value::Text(text.into())) };
    let (reload, picker) = cx.update(|window, cx| view.update(cx, |view, cx| {
        let picker = view.forms.stamp(ID).unwrap();
        let form = view.form.clone();
        view.note_typed(&form, &typed("previous"), window, cx);
        view.reload(window, cx);
        (std::mem::replace(&mut view.queue, Task::ready(())), picker)
    }));
    reload.await;
    let rest = cx.update(|window, cx| view.update(cx, |view, cx| {
        assert_eq!(view.review[key.as_ref()], Some(json!("previous")));
        assert_eq!(view.form.read(cx).value(&key), Some(Value::Text("old".into())));
        assert!(view.finish_plugins().is_empty());
        let path = example.home.path().join("sample/plugin.toml").to_string_lossy().into_owned();
        view.picked_paths(&picker, &spec::key(ID, "file"), vec![path.into()], window, cx);
        let form = view.form.clone();
        view.note_typed(&form, &typed("new"), window, cx);
        view.rest()
    }));
    runtime.spawn(rest).await.unwrap();
    let saved = example.snapshot().await;
    assert_eq!(saved.values()["title"], "new");
    assert!(!saved.is_set("file"));
    assert!(source.take().is_empty());
    example.kernel.close().await;
}

#[test]
fn files_directories_and_application_bundles_obey_the_platform_rule() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("Example.APP");
    let file = dir.path().join("notes.TXT");
    fs::create_dir(&bundle).unwrap();
    fs::write(&file, b"").unwrap();
    let mut files = setting("file", SettingKind::File, json!(""));
    let folders = setting("folder", SettingKind::Folder, json!(""));
    assert_eq!(paths_fit(&files, &json!(bundle)), cfg!(target_os = "macos"));
    assert_eq!(paths_fit(&folders, &json!(bundle)), !cfg!(target_os = "macos"));
    assert!(!paths_fit(&folders, &json!(file)));
    assert!(!paths_fit(&files, &json!(dir.path())));
    files.extra.insert("extensions".into(), json!(["txt"]));
    files.extra.insert("multiple".into(), json!(true));
    files.extra.insert("must_exist".into(), json!(true));
    assert!(paths_fit(&files, &json!([file])));
    assert!(!paths_fit(&files, &json!([file, dir.path().join("other.txt")])));
    assert!(!paths_fit(&files, &json!([file, bundle])));
}

#[tokio::test]
async fn an_unreadable_snapshot_cannot_be_replaced_by_values_from_facts_or_a_later_read() {
    let example = Example::new("rust").await;
    let path = example.home.path().join("engine/kept").join(ID).join("settings.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "{").unwrap();
    let mut known = facts();
    known.entries = vec![entry(ID, vec![setting("title", SettingKind::Text, json!("stale"))])];
    let broken = read(&mut known, Some(example.kernel.clone())).await;
    assert!(known.entries[0].values.failed);
    assert!(known.entries[0].settings.is_empty());
    fs::write(&path, r#"{"title":"fixed"}"#).unwrap();
    let (fresh, shown) = example.open().await;
    assert!(broken.stamp(ID).is_none());
    assert!(fresh.stamp(ID).is_some());
    assert_eq!(shown.values["title"], "fixed");
    example.kernel.close().await;
}
