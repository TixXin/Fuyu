use std::{fs, path::Path, sync::Arc, thread};

use app_kernel::{Hears, Kernel, Launch, Launching, Options, Patience, Preferences, Runner, SettingIssue, Status};
use futures::FutureExt;
use fuyu_api::{PluginRuntime::{self, Node, Rust}, SettingKind as Kind};
use serde_json::json;

use crate::{
    Desk, Entry, Facts, PluginCompletion as Done, PluginPatchError as Error, PluginSnapshot, SaveIssues,
    SaveOutcome, SaveTarget, Source,
    tests::{entry, setting, source::{Told, card}},
    window::writes::Writes,
};

const ID: &str = "@north/forms";

fn demo() -> (Entry, PluginSnapshot) {
    let form = entry(ID, vec![setting("name", Kind::Text, json!("old-input"))]);
    let snapshot = PluginSnapshot::demo(&form, Default::default()).unwrap();
    (form, snapshot)
}

#[test]
fn only_a_unique_declared_ordinary_key_can_identify_an_edit() {
    let issues = SaveIssues::default();
    let window = issues.window();
    let empty = issues.view();
    let (mut form, original) = demo();
    let mut marked = setting("marked", Kind::Text, json!(""));
    marked.extra.insert("secret_id".into(), json!("marker"));
    let mut records = setting("rows", Kind::List, json!([]));
    records.extra.insert("item_fields".into(), json!([setting("child", Kind::Text, json!(""))]));
    let long = "a".repeat(65);
    form.settings.extend([
        marked, records, setting("unknown", Kind::Unknown, json!(null)),
        setting("private", Kind::Password, json!(null)), setting("a/b", Kind::Text, json!("")),
        setting(&long, Kind::Text, json!("")), setting("same", Kind::Text, json!("")),
        setting("same", Kind::Password, json!(null)),
    ]);
    let snapshot = PluginSnapshot::demo(&form, Default::default()).unwrap();
    for key in ["missing", "unknown", "private", "marked", "rows", "child", "rows.child", "same", "a/b", long.as_str()] {
        assert!(window.begin_plugin(&form, key, Node, &snapshot).is_none());
        let SaveTarget::PluginSetting(location) = SaveTarget::plugin_setting(&form, key, Node) else { panic!() };
        assert_eq!(location.field(), None);
    }
    form.settings.push(setting("new", Kind::Text, json!("")));
    assert!(window.begin_plugin(&form, "new", Rust, &original).is_none());
    form.plugin = "@south/forms".into();
    assert!(window.begin_plugin(&form, "name", Node, &original).is_none());
    form.plugin = "../forms".into();
    let bad = PluginSnapshot::demo(&form, Default::default()).unwrap();
    assert!(window.begin_plugin(&form, "name", Node, &bad).is_none());
    assert!(Arc::ptr_eq(&empty, &issues.view()));
}

#[test]
fn a_demo_never_proves_an_installation_and_review_keeps_no_inputs() {
    let (mut form, original) = demo();
    form.values.drafts.insert("name".into(), json!("unsaved-draft"));
    let mut sample = card(ID, Status::Idle);
    sample.runtime = Node;
    let facts = Facts { entries: vec![form.clone()], cards: vec![sample], ..Default::default() };
    let issues = SaveIssues::default();
    let window = issues.window();
    let request = window.begin_plugin(&form, "name", Node, &original).unwrap();
    let id = request.id();
    let pending = issues.view();
    let first = issues.plugin_shown(&pending, &id).unwrap();
    assert_eq!(first.completion, None);
    assert_eq!(first.location.plugin(), Some(ID));
    assert_eq!(first.location.runtime(), Node);
    assert_eq!(first.location.field(), Some("name"));
    assert!(pending.entries[0].notice().is_none());
    assert!(!issues.acknowledge_shown(&pending, &id));
    form.values.insert("name".into(), json!("new-input"));
    let saved = PluginSnapshot::demo(&form, ["name".into()].into()).unwrap();
    request.finish(&Ok(saved.clone()), Some(&json!("new-input")));
    assert_eq!(id.plugin_completion(), Some(Done::NeedsCheck));
    assert_eq!(pending.entries[0].plugin(), Some(first));
    assert!(issues.plugin_shown(&pending, &id).is_none());
    let shown = issues.view();
    assert!(issues.plugin_field_shown(&shown, &id, &facts, &saved).is_none());
    let record = issues.plugin_shown(&shown, &id).unwrap();
    let output = format!("{shown:?} {record:?} {id:?}");
    for absent in ["old-input", "new-input", "unsaved-draft", "中name"] {
        assert!(!output.contains(absent));
    }
    let legacy = window.begin(SaveTarget::plugin_setting(&form, "name", Node));
    assert!(issues.plugin_shown(&issues.view(), &legacy.id()).is_none());
    legacy.finish(SaveOutcome::Saved);
    assert!(!issues.acknowledge_shown(&shown, &id));
    assert!(issues.acknowledge_shown(&issues.view(), &id));
}

#[test]
fn a_refusal_before_dispatch_and_the_same_error_after_dispatch_are_different() {
    let (form, original) = demo();
    let issues = SaveIssues::default();
    let window = issues.window();
    let begin = || window.begin_plugin(&form, "name", Rust, &original).unwrap();
    let before = begin();
    let edits = original.edits();
    let local = edits.patch_one(&Told::default(), ID, "name", None, 1, |_, _| Err(Error::Conflict));
    assert_eq!(local.unwrap_err(), Error::Conflict);
    before.not_sent();
    begin().finish(&Err(Error::Conflict), None);
    begin().finish(&Err(Error::Invalid(SettingIssue::InvalidValue)), None);
    begin().finish(&Err(Error::SaveFailed), None);
    begin().finish(&Err(Error::Unavailable), None);
    drop(begin());
    let shown = issues.view();
    let expected = [
        (Done::NotSent, SaveOutcome::NotWritten),
        (Done::NeedsCheck, SaveOutcome::NeedsCheck),
        (Done::NotWritten, SaveOutcome::NotWritten),
        (Done::Unknown, SaveOutcome::Unknown),
        (Done::Unknown, SaveOutcome::Unknown),
        (Done::Unknown, SaveOutcome::Unknown),
    ];
    assert_eq!(shown.entries.len(), expected.len());
    assert_eq!(shown.revision, 12);
    for (row, (done, outcome)) in shown.entries.iter().zip(expected) {
        assert_eq!(row.plugin().unwrap().completion, Some(done));
        assert_eq!(row.id.plugin_completion(), Some(done));
        assert_eq!(row.outcome, Some(outcome));
        assert_eq!(issues.retry_target(&row.id), None);
        assert!(window.claim_retry(&shown, &row.id).is_none());
        assert!(!issues.acknowledge(&row.id));
    }
}

#[test]
fn a_close_can_leave_one_failed_write_and_two_undelivered_edits() {
    let (form, original) = demo();
    let issues = SaveIssues::default();
    let window = issues.window();
    let queue: Writes = Writes::default();
    let [first, second, third] = [(); 3].map(|_| window.begin_plugin(&form, "name", Rust, &original).unwrap());
    let failed = first.id();
    let skipped = second.id();
    queue.push(Box::new(move |_| {
        first.finish(&Err(Error::SaveFailed), Some(&json!("never-retained")));
        Ok(None)
    }));
    for request in [second, third] {
        queue.push(Box::new(move |_| {
            request.not_sent();
            Ok(None)
        }));
    }
    drop(window);
    let next = issues.window();
    assert_ne!(failed.window(), next.generation());
    let (_, mut changes) = issues.subscribe();
    let pending = changes.view();
    thread::spawn(move || queue.rest(&Told::default())).join().unwrap();
    let done = changes.changed().now_or_never().unwrap().unwrap();
    assert_eq!(done.revision, pending.revision + 3);
    assert_eq!(changes.completed_revision(), done.revision);
    assert_eq!(changes.reload_revision(), pending.revision + 1);
    assert!(pending.entries.iter().all(|row| row.plugin().unwrap().completion.is_none()));
    let results: Vec<_> = done.entries.iter().map(|row| row.plugin().unwrap().completion.unwrap()).collect();
    assert_eq!(results, [Done::Unknown, Done::NotSent, Done::NotSent]);
    assert!(!issues.acknowledge_shown(&pending, &failed));
    assert!(!issues.acknowledge_shown(&Arc::new(done), &skipped));
    let shown = changes.view();
    let foreign = SaveIssues::default();
    let other = foreign.window().begin_plugin(&form, "name", Rust, &original).unwrap();
    assert_eq!(other.id().number(), failed.number());
    assert!(issues.plugin_shown(&shown, &other.id()).is_none());
    assert!(issues.plugin_shown(&foreign.view(), &failed).is_none());
    assert!(!issues.acknowledge_shown(&shown, &other.id()));
    assert!(issues.acknowledge_shown(&shown, &skipped));
    assert!(!issues.acknowledge_shown(&shown, &failed));
    assert_eq!(issues.view().entries.len(), 2);
    assert_eq!(issues.view().entries[0].id, failed);
}

struct Off;

impl Runner for Off {
    fn available(&self, _: PluginRuntime) -> bool { true }

    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        panic!("核对保存结果不应启动插件")
    }
}

async fn install(kernel: &Kernel, home: &Path, runtime: PluginRuntime) {
    let folder = home.join(runtime.as_str());
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(if runtime == Rust { "plugin.wasm" } else { "plugin.mjs" }), b"unused").unwrap();
    let manifest = format!(r#"
id = "{ID}"
runtime = "{}"
version = "1.0.0"
license = "MIT"
icon = "box"
title = {{ zh = "表单", en = "Forms" }}
summary = {{ zh = "核对", en = "Review" }}
settings = [
  {{ key = "name", kind = "text", default = "initial", title = {{ zh = "名字", en = "Name" }} }},
  {{ key = "folder", kind = "folder", default = "", title = {{ zh = "目录", en = "Folder" }} }}
]
"#, runtime.as_str());
    fs::write(folder.join("plugin.toml"), manifest).unwrap();
    kernel.install_local(folder, app_kernel::Source::File, Patience::User, true).await.unwrap();
}

async fn setup(runtime: PluginRuntime) -> (tempfile::TempDir, Arc<Kernel>, Desk) {
    let home = tempfile::tempdir().unwrap();
    let kernel = Arc::new(Kernel::new(Options {
        home: home.path().join("engine"), runner: Arc::new(Off), tells: Arc::new(|_| {}),
        locale: "zh-CN".into(), utc_offset_min: Box::new(|| 0), fallback: Default::default(),
        limits: Default::default(), runtime: tokio::runtime::Handle::current(),
    }));
    install(&kernel, home.path(), runtime).await;
    let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    desk.ready(kernel.clone());
    (home, kernel, desk)
}

fn read(desk: &Desk) -> (Facts, PluginSnapshot) {
    let mut fresh = desk.fresh_facts();
    let snapshot = fresh.snapshots.remove(ID).unwrap().unwrap();
    (fresh.facts, snapshot)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_late_success_cannot_clear_another_windows_failure_on_the_same_key() {
    for runtime in [Rust, Node] {
        let (_home, kernel, desk) = setup(runtime).await;
        let issues = desk.save_issues().unwrap();
        let (facts, original) = read(&desk);
        let first = issues.window();
        let early = first.begin_plugin(&facts.entries[0], "name", runtime, &original).unwrap();
        let early_id = early.id();
        let queue: Writes = Writes::default();
        let session = original.edits();
        queue.push(Box::new(move |source| {
            let value = json!("queued-value");
            let result = session.patch_one(source, ID, "name", Some(value.clone()), 1, |_, _| Ok(()));
            early.finish(&result, Some(&value));
            Ok(None)
        }));
        drop(first);
        let second = issues.window();
        let later = second.begin_plugin(&facts.entries[0], "name", runtime, &original).unwrap();
        let later_id = later.id();
        assert_ne!(early_id.window(), later_id.window());
        later.finish(&Err(Error::TooLarge), None);
        let before = issues.view();
        assert_eq!(before.entries[0].plugin().unwrap().completion, None);
        assert!(issues.plugin_field_shown(&before, &early_id, &facts, &original).is_none());
        queue.rest(&desk);
        let shown = issues.view();
        assert_eq!(shown.entries.len(), 2);
        assert_eq!(early_id.plugin_completion(), Some(Done::Saved));
        assert_eq!(later_id.plugin_completion(), Some(Done::NotWritten));
        assert!(!issues.acknowledge_shown(&before, &later_id));
        let (latest, current) = read(&desk);
        assert_eq!(current.values()["name"], "queued-value");
        assert!(issues.plugin_field_shown(&before, &later_id, &latest, &current).is_none());
        let location = issues.plugin_field_shown(&shown, &later_id, &latest, &current).unwrap();
        assert_eq!((location.plugin(), location.runtime(), location.field()), (Some(ID), runtime, Some("name")));
        assert!(issues.acknowledge_shown(&shown, &early_id));
        assert_eq!(issues.view().entries, shown.entries[1..]);
        assert!(!format!("{shown:?}").contains("queued-value"));
        kernel.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_receipt_must_match_the_value_and_distinguish_set_from_clear() {
    let (_home, kernel, desk) = setup(Node).await;
    let issues = desk.save_issues().unwrap();
    let (facts, original) = read(&desk);
    let window = issues.window();
    let begin = || window.begin_plugin(&facts.entries[0], "name", Node, &original).unwrap();
    let edits = original.edits();
    let value = json!("initial");
    let set = edits.patch_one(&desk, ID, "name", Some(value.clone()), 1, |_, _| Ok(()));
    begin().finish(&set, Some(&value));
    begin().finish(&set, None);
    begin().finish(&set, Some(&json!("other")));
    let clear = edits.patch_one(&desk, ID, "name", None, 2, |_, _| Ok(()));
    begin().finish(&clear, Some(&value));
    begin().finish(&clear, None);
    let outcomes: Vec<_> = issues.view().entries.iter().map(|row| row.outcome.unwrap()).collect();
    use SaveOutcome::{NeedsCheck, Saved};
    assert_eq!(outcomes, [Saved, NeedsCheck, NeedsCheck, NeedsCheck, Saved]);
    kernel.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_replacement_with_the_same_version_and_fields_never_inherits_the_location() {
    for (runtime, changed) in [(Rust, Node), (Node, Rust)] {
        let (home, kernel, desk) = setup(runtime).await;
        let issues = desk.save_issues().unwrap();
        let window = issues.window();
        let (mut facts, original) = read(&desk);
        let owner = original.installation().unwrap();
        let form = &facts.entries[0];
        assert!(window.begin_plugin(form, "folder", changed, &original).is_none());
        let one = window.begin_plugin(form, "folder", runtime, &original).unwrap();
        let late = window.begin_plugin(form, "folder", runtime, &original).unwrap();
        let id = one.id();
        let late_id = late.id();
        one.finish(&Err(Error::InvalidPath), Some(&json!("/private/sample")));
        let shown = issues.view();
        let locate = |facts: &Facts, current: &PluginSnapshot| issues.plugin_field_shown(&shown, &id, facts, current);
        assert_eq!(locate(&facts, &original).unwrap().field(), Some("folder"));
        assert!(!format!("{shown:?}").contains("/private/sample"));
        assert!(!format!("{shown:?}").contains("InvalidPath"));
        let sample = PluginSnapshot::demo(form, Default::default()).unwrap();
        assert!(locate(&facts, &sample).is_none());
        facts.cards[0].runtime = changed;
        assert!(locate(&facts, &original).is_none());
        facts.cards[0].runtime = runtime;
        let other = if cfg!(windows) { "macos" } else { "windows" };
        let fields = &mut facts.entries[0].settings;
        fields[1].extra.insert("show_if".into(), json!({"key": "name", "is": "initial"}));
        fields[0].systems = vec![other.into()];
        assert!(locate(&facts, &original).is_none());
        facts.entries[0].settings.retain(|s| s.key != "folder");
        assert!(locate(&facts, &original).is_none());
        install(&kernel, home.path(), runtime).await;
        let (again, replacement) = read(&desk);
        assert!(locate(&again, &replacement).is_none());
        late.finish(&Ok(replacement.clone()), None);
        assert_eq!(late_id.plugin_completion(), Some(Done::NeedsCheck));
        drop(original);
        let recent = window.begin_plugin(&again.entries[0], "folder", runtime, &replacement).unwrap();
        let recent_id = recent.id();
        recent.not_sent();
        let now = issues.view();
        assert!(issues.plugin_field_shown(&now, &recent_id, &again, &replacement).is_some());
        kernel.uninstall(ID, true).await.unwrap();
        let missing = desk.fresh_facts();
        assert!(!missing.snapshots.contains_key(ID));
        assert!(issues.plugin_field_shown(&now, &recent_id, &missing.facts, &replacement).is_none());
        install(&kernel, home.path(), changed).await;
        let (switched, current) = read(&desk);
        assert_eq!(switched.card(ID).unwrap().runtime, changed);
        assert!(issues.plugin_field_shown(&now, &recent_id, &switched, &current).is_none());
        assert_eq!(issues.plugin_shown(&now, &recent_id).unwrap().location.runtime(), runtime);
        kernel.close().await;
        drop((desk, kernel));
        assert!(owner.upgrade().is_none());
        assert_eq!(id.plugin_completion(), Some(Done::NotWritten));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn two_omitted_requests_report_late_outcomes_without_reviving_an_old_batch() {
    let (_home, kernel, desk) = setup(Rust).await;
    let issues = desk.save_issues().unwrap();
    let window = issues.window();
    let (facts, original) = read(&desk);
    let begin = || window.begin_plugin(&facts.entries[0], "name", Rust, &original).unwrap();
    let first = begin();
    let second = begin();
    let pending: Vec<_> = (0..64).map(|_| begin()).collect();
    let full = issues.view();
    assert_eq!(full.entries.len(), 64);
    assert_eq!((full.omitted, full.omitted_pending), (0, 2));
    assert!(!issues.acknowledge_omitted(&full));
    let id = first.id();
    first.not_sent();
    let batch = issues.view();
    assert_eq!(id.plugin_completion(), Some(Done::NotSent));
    assert!(issues.plugin_shown(&batch, &id).is_none());
    assert_eq!((batch.omitted, batch.omitted_pending), (1, 1));
    assert!(issues.acknowledge_omitted(&batch));
    assert_eq!(issues.view().omitted_pending, 1);
    let abandoned = second.id();
    drop(second);
    let latest = issues.view();
    assert_eq!(abandoned.plugin_completion(), Some(Done::Unknown));
    assert_eq!((latest.omitted, latest.omitted_pending), (1, 0));
    assert_eq!(latest.entries, full.entries);
    assert!(!issues.acknowledge_omitted(&batch));
    assert!(issues.acknowledge_omitted(&latest));
    let late = pending[0].id();
    let more = begin();
    assert_eq!(issues.view().omitted_pending, 1);
    let mut waiting = pending.into_iter();
    let clear = original.edits().patch_one(&desk, ID, "name", None, 1, |_, _| Ok(()));
    waiting.next().unwrap().finish(&clear, None);
    assert_eq!(late.plugin_completion(), Some(Done::Saved));
    let checked = issues.view();
    assert_eq!((checked.omitted, checked.omitted_pending), (0, 0));
    assert_eq!(checked.entries.len(), 64);
    drop((waiting, more));
    assert_eq!(issues.view().entries.len(), 64);
    kernel.close().await;
}
