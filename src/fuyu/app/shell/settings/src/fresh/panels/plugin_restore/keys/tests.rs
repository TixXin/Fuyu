use std::{fs, sync::Arc, time::Duration};

use app_kernel::{Hears, Kernel, Launch, Launching, Options, Patience, Preferences, Runner, Running};
use fuyu_api::{Inbound, Outbound, PluginRuntime, Ready, raw, read_batch};
use gpui::TestAppContext;
use tokio::{runtime::Runtime, sync::Notify};

use super::*;
use crate::{Desk, Source, Target, tests::screen::{changes, open_on, wait}};

const RUST: &str = "@one/rust";
const NODE: &str = "@two/node";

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
    started: Arc<Notify>,
    kernel: Arc<Kernel>,
    desk: Arc<Desk>,
}

impl Fixture {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
        let started = Arc::new(Notify::new());
        let signal = started.clone();
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("engine"),
            runner: Arc::new(Host),
            tells: Arc::new(move |news| {
                if matches!(news, app_kernel::News::Status { status: Status::Running, .. }) { signal.notify_one(); }
            }),
            runtime: runtime.handle().clone(),
            locale: "en".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Default::default(),
        }));
        let desk = Arc::new(Desk::new(Preferences::open(home.path().join("settings.json")).0));
        desk.ready(kernel.clone());
        let f = Self { home, runtime, started, kernel, desk };
        f.install(RUST);
        f.install(NODE);
        f.kernel.set_key(RUST, "open", Some("F8")).unwrap();
        f.kernel.set_key(NODE, "open", Some("")).unwrap();
        f.kernel.set_key(RUST, "same", Some("F9")).unwrap();
        f
    }

    fn install(&self, id: &str) {
        let (kind, code, key) = if id == RUST { ("rust", "plugin.wasm", "F6") } else { ("node", "plugin.mjs", "F7") };
        let folder = self.home.path().join(kind);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(code), b"unused").unwrap();
        let extra = if id == RUST {
            r#", { id = "same", key = "F9", title = {zh = "手选默认", en = "Explicit default"} },
            { id = "absent", key = "F11", title = {zh = "未指定", en = "Unset"} }"#
        } else { "" };
        fs::write(folder.join("plugin.toml"), format!(r#"
id = "{id}"
runtime = "{kind}"
version = "1.0.0"
license = "MIT"
icon = "box"
title = {{ zh = "演示", en = "Demo" }}
summary = {{ zh = "", en = "" }}
commands = [
    {{ id = "open", title = {{ zh = "打开", en = "Open" }}, key = "{key}" }}{extra}
]
"#)).unwrap();
        self.runtime.block_on(async {
            self.kernel.install(folder, false, Patience::User).await.unwrap();
            tokio::time::timeout(Duration::from_secs(5), self.started.notified()).await.unwrap();
        });
    }

    fn known(&self) -> Known {
        let (fresh, switches, keys) = self.desk.fresh_facts_with_commands();
        Known { facts: Arc::new(fresh.facts), switches, keys, ..Known::default() }
    }

    fn raw(&self, owner: &str, command: &str) -> Option<String> {
        self.kernel.key_snapshot(owner, command).unwrap().override_key().map(str::to_owned)
    }
}

fn id(plugin: &str) -> SharedString {
    format!("{}|{}", pages::PLUGIN_KEYS, commands::key(plugin, "open")).into()
}

#[gpui::test]
fn same_version_reinstall_invalidates_only_its_own_shortcut(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let f = Fixture::new();
    let (view, cx) = open_on(cx, f.desk.clone(), Target::Page(crate::GENERAL), 1080.0);
    changes(cx);
    view.update_in(cx, |view, window, cx| {
        let restore = &view.panels.restore;
        assert_eq!(restore.keys.0.len(), 2);
        view.restore_settings(restore.revision, vec![id(RUST), id(NODE)], window, cx);
        assert!(view.panels.restore.busy());
        assert_eq!(view.panels.restore.past.count(), 0);
    });
    wait(cx);
    assert_eq!(f.raw(RUST, "open"), None);
    assert_eq!(f.raw(NODE, "open"), None);
    view.update_in(cx, |view, _, _| {
        let restore = &view.panels.restore;
        assert_eq!((restore.report.done, restore.past.count()), (2, 2));
        assert!(restore.past.host.is_empty());
    });
    f.install(RUST);
    view.update_in(cx, |view, _, cx| view.reload(cx));
    wait(cx);
    view.update_in(cx, |view, window, cx| {
        let restore = &view.panels.restore;
        assert_eq!((restore.report.expired, restore.past.count()), (1, 1));
        view.undo_restore(restore.revision, window, cx);
    });
    wait(cx);
    assert_eq!(f.raw(RUST, "open"), None);
    assert_eq!(f.raw(NODE, "open").as_deref(), Some(""));
    assert_eq!(f.raw(RUST, "same").as_deref(), Some("F9"));
    assert_eq!(f.raw(RUST, "absent"), None);
    f.runtime.block_on(f.kernel.close());
}

#[test]
fn rereading_neither_mints_a_receipt_nor_renews_one_after_a_round_trip() {
    let f = Fixture::new();
    let before = f.known();
    let (index, mut groups) = pages::Index::read(&before, Lang::En, &Default::default(), &Default::default());
    let mut rows = Rows::default();
    rows.rebuild(&mut groups, &index, &before, Lang::En);
    let mut batch = Batch::default();
    let mut answers = Vec::new();
    for owner in [RUST, NODE] {
        let request = rows.get(&id(owner)).ok().unwrap().clone();
        let mut answer = request.send(f.desk.as_ref());
        assert!(matches!(answer.result, Ok((KeyOutcome::Saved, Some(_)))));
        if owner == NODE {
            answer.result = Ok((KeyOutcome::Saved, None));
        }
        answers.push(answer);
    }
    batch.receive_keys(answers, &f.known(), true);
    assert_eq!((batch.report.done, batch.report.unconfirmed, batch.saved.count()), (1, 1, 1));
    let original = batch.saved.keys.pop().unwrap();
    assert_eq!(original.kept.as_deref(), Some("F8"));
    f.kernel.set_key(RUST, "open", Some("F12")).unwrap();
    f.kernel.set_key(RUST, "open", None).unwrap();
    assert!(original.current(&f.known()).is_err());
    assert_eq!(original.send(f.desk.as_ref()).result, Err(KeyError::Conflict));
    assert_eq!(f.raw(RUST, "open"), None);
    f.runtime.block_on(f.kernel.close());
}
