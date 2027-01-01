use std::{fs, sync::Arc, time::Duration};

use app_kernel::{Hears, Kernel, Launch, Launching, News, Options, Patience, Preferences, Runner, Running, Status};
use app_kit::{Lang, Spec, install};
use fuyu_api::{Inbound, Outbound, PluginRuntime, Ready, raw, read_batch};
use gpui::{TestAppContext, VisualTestContext};
use tokio::{runtime::Runtime, sync::Notify, time::timeout};

use super::*;
use crate::{
    Desk, NoKeys, NotFree, OpenFresh, Source, Target, fresh::pages, island_keys, pages::SHORTCUTS,
    tests::{lock, screen::{nodes, open_on, wait}, source::Told},
};

const PLUGIN: &str = "@one/receipt";
const OPEN: &str = "open";

struct Host;
struct Instance(Arc<dyn Hears>);

impl Runner for Host {
    fn available(&self, _: PluginRuntime) -> bool { true }

    fn launch(&self, _: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        Box::pin(async move { Ok(Arc::new(Instance(hears)) as Arc<dyn Running>) })
    }
}

impl Running for Instance {
    fn turn(&self, _: u32, batch: Vec<u8>) {
        let replies: Vec<_> = read_batch(&batch).into_iter().filter_map(|message| match message.unwrap() {
            Inbound::Start(start) => Some(Outbound::Done { id: start.id, body: raw(&Ready::default()).unwrap() }),
            Inbound::Stop { id } => Some(Outbound::Done { id, body: raw(&()).unwrap() }),
            _ => None,
        }).collect();
        self.0.answer(serde_json::to_vec(&replies).unwrap(), true);
    }

    fn stop(&self) {}
}

struct Fixture {
    home: tempfile::TempDir,
    runtime: Runtime,
    kernel: Arc<Kernel>,
    running: Arc<Notify>,
    desk: Arc<Desk>,
    kept: Preferences,
}

impl Fixture {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
        let running = Arc::new(Notify::new());
        let started = running.clone();
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("engine"),
            runner: Arc::new(Host),
            tells: Arc::new(move |news| {
                if matches!(news, News::Status { status: Status::Running, .. }) { started.notify_one(); }
            }),
            runtime: runtime.handle().clone(),
            locale: "en".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Default::default(),
        }));
        let kept = Preferences::open(home.path().join("settings.json")).0;
        let desk = Arc::new(Desk::new(kept.clone()));
        desk.ready(kernel.clone());
        Self { home, runtime, kernel, running, desk, kept }
    }

    fn add(&self, kind: PluginRuntime) {
        let folder = self.home.path().join(kind.as_str());
        fs::create_dir_all(&folder).unwrap();
        let code = if kind == PluginRuntime::Node { "plugin.mjs" } else { "plugin.wasm" };
        fs::write(folder.join(code), b"unused").unwrap();
        fs::write(folder.join("plugin.toml"), format!(r#"
id = "{PLUGIN}"
runtime = "{}"
version = "1.0.0"
license = "MIT"
icon = "box"
title = {{ zh = "快捷键", en = "Keys" }}
summary = {{ zh = "", en = "" }}
commands = [
    {{ id = "{OPEN}", title = {{ zh = "打开", en = "Open" }}, key = "F6" }},
    {{ id = "other", title = {{ zh = "其他", en = "Other" }} }}
]
"#, kind.as_str())).unwrap();
        self.runtime.block_on(async {
            self.kernel.install(folder, false, Patience::User).await.unwrap();
            timeout(Duration::from_secs(5), self.running.notified()).await.unwrap();
        });
    }

    fn read(&self, id: &str) -> CommandKey {
        self.desk.fresh_facts_with_commands().2.rows().iter()
            .find(|one| one.row().plugin == PLUGIN && one.row().id == id).unwrap().clone()
    }

    fn save(&self, before: &CommandKey, key: Option<&str>) -> CommandKey {
        let source: &dyn Source = self.desk.as_ref();
        let (outcome, receipt) = source.set_command_key_with_receipt(before, key).unwrap();
        assert_eq!(outcome, KeyOutcome::Saved);
        let saved = receipt.unwrap();
        assert_eq!(saved.snapshot().unwrap().override_key(), key);
        assert_eq!(saved.snapshot(), self.read(&before.row().id).snapshot());
        saved
    }
}

#[test]
fn a_receipt_can_be_spent_directly_but_never_renewed_by_value() {
    for kind in [PluginRuntime::Rust, PluginRuntime::Node] {
        let f = Fixture::new();
        f.add(kind);
        let source: &dyn Source = f.desk.as_ref();
        let first = f.read(OPEN);
        let a = f.save(&first, Some("F6"));
        assert_eq!(a.row().key, first.row().key);
        assert_eq!(source.set_command_key_with_receipt(&a, Some("F6")), Ok((KeyOutcome::Unchanged, None)));
        let b = f.save(&a, Some(""));
        let again = f.save(&b, Some("F6"));
        assert_ne!(a.snapshot(), again.snapshot());
        assert_eq!(source.set_command_key_with_receipt(&a, None), Err(KeyError::Conflict));
        let followed = f.save(&again, None);
        assert_eq!(followed.row().key, "F6");
        assert_eq!(source.set_command_key_with_receipt(&first, Some("F7")), Err(KeyError::Conflict));
        f.runtime.block_on(f.kernel.close());
    }
}

#[test]
fn a_new_read_or_another_installation_cannot_supply_a_missing_receipt() {
    use KeyOutcome::{Saved, Unchanged};
    let f = Fixture::new();
    f.add(PluginRuntime::Node);
    let first = f.read(OPEN);
    let saved = f.save(&first, Some(""));
    let other = f.save(&f.read("other"), Some(""));
    assert!(first.receipt(Saved, Some(""), Some(saved.clone())).is_some());
    assert!(first.receipt(Unchanged, Some(""), Some(saved.clone())).is_none());
    assert!(first.receipt(Saved, Some(""), None).is_none());
    assert!(first.receipt(Saved, Some(""), Some(f.read(OPEN))).is_none());
    assert!(first.receipt(Saved, Some(""), Some(other)).is_none());
    f.add(PluginRuntime::Node);
    assert_eq!(f.desk.set_command_key_with_receipt(&saved, None), Err(KeyError::Conflict));
    let replacement = f.save(&f.read(OPEN), Some("F7"));
    assert!(first.receipt(Saved, Some("F7"), Some(replacement)).is_none());
    f.runtime.block_on(f.kernel.close());
}

#[gpui::test]
fn the_queue_is_not_a_save_and_late_errors_leave_the_next_recording_alone(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let f = Fixture::new();
    f.add(PluginRuntime::Rust);
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let given = OpenFresh { source: f.desk.clone(), kept: f.kept.clone(), island: None };
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(given, window, cx));
    cx.run_until_parked();
    let key = commands::key(PLUGIN, OPEN);
    view.update_in(cx, |view, window, cx| {
        view.go(pages::PLUGIN_KEYS.into(), window, cx);
        view.begin_command_listen(&key);
        assert!(!view.set_keys(&key, "F6".into(), window, cx));
        view.end_command_listen(window, cx);
        assert!(!view.has_topic_undo());
    });
    cx.run_until_parked();
    let saved = f.read(OPEN);
    assert_eq!(saved.snapshot().unwrap().override_key(), Some("F6"));
    view.update_in(cx, |view, window, cx| {
        assert!(view.has_topic_undo());
        let stamp = view.undo_stamp;
        assert!(!view.set_keys(&key, "Ctrl++".into(), window, cx));
        view.begin_command_listen(&key);
        view.say_problem(Word::NotSaved, "newer", cx);
        assert_eq!(view.undo_stamp, stamp);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        assert_eq!(view.problem.as_ref().unwrap().why, "newer");
        assert!(view.has_topic_undo());
        assert_eq!(view.command_keys.heard.as_ref().unwrap().original.as_ref(), Some(&saved));
        view.end_command_listen(window, cx);
    });
    cx.run_until_parked();
    assert_eq!(f.read(OPEN), saved);
    f.runtime.block_on(f.kernel.close());
}

#[gpui::test]
fn undo_follows_only_the_previous_receipt_even_when_the_display_is_unchanged(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let f = Fixture::new();
    f.add(PluginRuntime::Node);
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let given = OpenFresh { source: f.desk.clone(), kept: f.kept.clone(), island: None };
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(given, window, cx));
    cx.run_until_parked();
    let key = commands::key(PLUGIN, OPEN);
    view.update_in(cx, |view, window, cx| view.go(pages::PLUGIN_KEYS.into(), window, cx));
    for (keys, count) in [("F6", 1), ("F6", 1), ("", 2)] {
        view.update_in(cx, |view, window, cx| {
            view.begin_command_listen(&key);
            view.end_command_listen(window, cx);
            assert!(!view.set_keys(&key, keys.into(), window, cx));
        });
        cx.run_until_parked();
        view.read_with(cx, |view, _| assert_eq!(view.command_keys.saved.len(), count));
    }
    view.update_in(cx, |view, window, cx| view.undo_topic(window, cx));
    cx.run_until_parked();
    let a = f.read(OPEN);
    assert_eq!(a.snapshot().unwrap().override_key(), Some("F6"));
    view.read_with(cx, |view, _| {
        assert!(view.has_topic_undo());
        assert_eq!(view.command_keys.saved.back().unwrap().after.snapshot(), a.snapshot());
    });
    let b = f.save(&a, Some("F7"));
    let again = f.save(&b, Some("F6"));
    view.update_in(cx, |view, window, cx| view.undo_topic(window, cx));
    cx.run_until_parked();
    assert_eq!(f.read(OPEN).snapshot(), again.snapshot());
    view.read_with(cx, |view, cx| {
        assert!(!view.has_topic_undo());
        assert_eq!(view.problem.as_ref().unwrap().why, Word::KeysMoved.shared(Theme::of(cx).lang));
    });
    f.runtime.block_on(f.kernel.close());
}

#[gpui::test]
fn an_unconfirmed_save_is_a_note_and_only_builtins_can_use_the_unchecked_source(cx: &mut TestAppContext) {
    use crate::tests::source::Said;

    cx.executor().allow_parking();
    let f = Fixture::new();
    f.add(PluginRuntime::Node);
    f.kernel.set_own_commands(island_keys::OWNER, island_keys::commands());
    let original = f.read(OPEN);
    let told = Arc::new(Told::default());
    *lock(&told.facts) = f.desk.facts();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let given = OpenFresh { source: told.clone(), kept: f.kept.clone(), island: None };
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(given, window, cx));
    cx.run_until_parked();
    told.take();
    view.update_in(cx, |view, window, cx| {
        view.go(pages::PLUGIN_KEYS.into(), window, cx);
        let key = commands::key(PLUGIN, OPEN);
        assert!(!view.set_keys(&key, "F8".into(), window, cx));
    });
    cx.run_until_parked();
    assert!(told.take().is_empty());
    view.update_in(cx, |view, window, cx| {
        view.problem = None;
        view.command_saved(CommandReply {
            serial: view.changes, original, result: Ok((KeyOutcome::Saved, None)), current: true,
        }, None, cx);
        let note = view.problem.as_ref().unwrap();
        assert!(note.is_note && note.what.contains(Word::SavedSetting.text(Theme::of(cx).lang)));
        assert!(!view.has_topic_undo());
        let own = commands::key(island_keys::OWNER, island_keys::OPEN);
        assert!(view.set_keys(&own, "F9".into(), window, cx));
    });
    cx.run_until_parked();
    assert_eq!(told.take(), [Said::Key(island_keys::OWNER.into(), island_keys::OPEN.into(), Some("F9".into()))]);
    f.runtime.block_on(f.kernel.close());
}

#[gpui::test]
fn the_words_go_away_once_the_keys_are_free(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let f = Fixture::new();
    f.add(PluginRuntime::Rust);
    let key = f.read(OPEN).row().key.clone();
    f.desk.keys_not_free(vec![NotFree { plugin: PLUGIN.into(), command: OPEN.into(), key, why: NoKeys::Taken }]);
    let target = Target::Field { page: SHORTCUTS, plugin: Some(PLUGIN.into()), key: OPEN.into() };
    let (shown, cx) = open_on(cx, f.desk.clone(), target, 760.0);
    let said = |cx: &mut VisualTestContext| {
        let word = Word::KeysTaken.text(Lang::En);
        nodes(cx).iter().any(|node| node.description() == Some(word))
    };
    assert!(said(cx));
    f.desk.keys_not_free(Vec::new());
    shown.update_in(cx, |shown, _, cx| shown.reload(cx));
    wait(cx);
    assert!(!said(cx));
    f.runtime.block_on(f.kernel.close());
}
