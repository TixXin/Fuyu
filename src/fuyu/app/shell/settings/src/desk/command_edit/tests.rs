use std::{fs, sync::Arc, time::Duration};

use app_kernel::{
    Hears, Kernel, KeyError, KeyOutcome::{Saved, Unchanged}, Launch, Launching, News, Options,
    Patience, Preferences, Runner, Running, Status,
};
use fuyu_api::{
    Inbound, Outbound, PluginRuntime::{self, Node, Rust}, Ready, raw, read_batch,
};
use tokio::{sync::Notify, time::timeout};

use super::{Busy, Conflict, Unavailable, pair};
use crate::{
    CommandKey, CommandKeys, Desk, NoKeys, NotFree, Source, island_keys,
    tests::{lock, source::Told, words},
};

const A: &str = "@one/keys";
const B: &str = "@two/keys";
const OPEN: &str = island_keys::OPEN;
const COMMANDS: &str = r#"
commands = [
    { id = "open-island", title = { zh = "打开", en = "Open" }, key = "Ctrl+Enter", mac_key = "Cmd+Enter" },
    { id = "list", title = { zh = "列出", en = "List" } }
]
"#;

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
        let mut replies = Vec::new();
        for message in read_batch(&batch) {
            let (id, body) = match message.unwrap() {
                Inbound::Start(start) => (start.id, raw(&Ready::default())),
                Inbound::Stop { id } => (id, raw(&())),
                _ => continue,
            };
            replies.push(Outbound::Done { id, body: body.unwrap() });
        }
        self.0.answer(serde_json::to_vec(&replies).unwrap(), true);
    }

    fn stop(&self) {}
}

struct Fixture {
    home: tempfile::TempDir,
    kernel: Arc<Kernel>,
    desk: Desk,
    running: Arc<Notify>,
}

impl Fixture {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let running = Arc::new(Notify::new());
        let started = running.clone();
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("engine"),
            runner: Arc::new(Host),
            tells: Arc::new(move |news| {
                if matches!(news, News::Status { status: Status::Running, .. }) {
                    started.notify_one();
                }
            }),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Default::default(),
            runtime: tokio::runtime::Handle::current(),
        }));
        let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
        desk.ready(kernel.clone());
        Self { home, kernel, desk, running }
    }

    async fn install(&self, id: &str, runtime: PluginRuntime, declarations: &str) {
        let folder = self.home.path().join(id).join(runtime.as_str());
        fs::create_dir_all(&folder).unwrap();
        let code = if runtime == Node { "plugin.mjs" } else { "plugin.wasm" };
        fs::write(folder.join(code), b"unused").unwrap();
        let manifest = format!(r#"
id = "{id}"
runtime = "{}"
version = "1.0.0"
license = "MIT"
icon = "box"
title = {{ zh = "同名", en = "Same" }}
summary = {{ zh = "", en = "" }}
{declarations}
"#, runtime.as_str());
        fs::write(folder.join("plugin.toml"), manifest).unwrap();
        self.kernel.install(folder, false, Patience::User).await.unwrap();
        timeout(Duration::from_secs(5), self.running.notified()).await.unwrap();
    }

    fn keys(&self) -> CommandKeys {
        self.desk.fresh_facts_with_commands().2
    }

    fn latest(&self, before: &CommandKey) -> CommandKey {
        self.keys().current_for(before).unwrap().clone()
    }
}

fn find<'a>(keys: &'a CommandKeys, plugin: &str, id: &str) -> &'a CommandKey {
    keys.rows().iter().find(|key| key.row().plugin == plugin && key.row().id == id).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_displayed_row_and_its_edit_always_come_from_the_same_read() {
    let f = Fixture::new();
    f.install(A, Rust, COMMANDS).await;
    f.install(B, Node, COMMANDS).await;
    let (mut fresh, switches) = f.desk.fresh_facts_with_switches();
    assert!(fresh.snapshots.is_empty());
    let old = &mut fresh.facts.commands[0];
    old.plugin_title = words("旧插件", "Old");
    old.title = words("旧命令", "Old");
    f.kernel.set_usual_keys(|key| format!("Shift+{key}"));
    f.kernel.set_key(A, OPEN, Some("Ctrl+Alt+K")).unwrap();
    let refused = NotFree {
        plugin: A.into(), command: OPEN.into(), key: "alt + control + k".into(), why: NoKeys::Taken,
    };
    let keys = pair(
        &mut fresh, &switches, &f.kernel.key_snapshots(), f.kernel.plugins_with_switches(),
        std::slice::from_ref(&refused),
    );
    assert_eq!(keys.rows().len(), 4);
    for (key, displayed) in keys.rows().iter().zip(&fresh.facts.commands) {
        assert_eq!(key.row(), displayed);
        assert_eq!(displayed.plugin_title.en, "Same");
        assert_eq!(displayed.title, key.snapshot().unwrap().command().title);
    }
    let usual = if cfg!(target_os = "macos") { "Shift+Cmd+Enter" } else { "Shift+Ctrl+Enter" };
    let a = find(&keys, A, OPEN);
    assert_eq!(a.row().key, "Ctrl+Alt+K");
    assert_eq!(a.row().usual, usual);
    assert_eq!(a.row().not_free, Some(NoKeys::Taken));
    assert_eq!(a.snapshot().unwrap().override_key(), Some("Ctrl+Alt+K"));
    assert_eq!(a.snapshot().unwrap().runtime(), Rust);
    let b = find(&keys, B, OPEN);
    assert_eq!(b.snapshot().unwrap().runtime(), Node);
    assert_eq!(b.row().key, usual);
    assert_eq!(b.row().not_free, None);
    assert_eq!(b.row().held_by, None);
    assert!(b.snapshot().unwrap().holds_key());
    let installed = switches.for_card(fresh.facts.card(B).unwrap()).unwrap();
    assert_eq!(keys.for_plugin(installed).unwrap().count(), 2);
    f.desk.keys_not_free(vec![refused]);
    assert_eq!(f.latest(a).row().not_free, Some(NoKeys::Taken));
    f.kernel.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn recording_the_default_disabling_and_resetting_are_distinct_even_after_undo() {
    for runtime in [Rust, Node] {
        let f = Fixture::new();
        f.install(A, runtime, COMMANDS).await;
        let source: &dyn Source = &f.desk;
        let keys = f.keys();
        let open = find(&keys, A, OPEN);
        let empty = find(&keys, A, "list");
        let usual = if cfg!(target_os = "macos") { "Cmd+Enter" } else { "Ctrl+Enter" };
        assert_eq!(open.row().key, usual);
        assert_eq!(open.snapshot().unwrap().override_key(), None);
        assert_eq!(source.set_command_key(open, None), Ok(Unchanged));
        assert_eq!(source.set_command_key(open, Some(usual)), Ok(Saved));
        let explicit = f.latest(open);
        assert_eq!(explicit.row(), open.row());
        assert_eq!(explicit.snapshot().unwrap().override_key(), Some(usual));
        assert_eq!(source.set_command_key(&explicit, Some("")), Ok(Saved));
        let disabled = f.latest(&explicit);
        assert_eq!(disabled.row().key, "");
        assert_eq!(disabled.snapshot().unwrap().override_key(), Some(""));
        assert_eq!(source.set_command_key(&disabled, None), Ok(Saved));
        let restored = f.latest(&disabled);
        assert_eq!(restored.snapshot().unwrap().override_key(), None);
        assert_eq!(source.set_command_key(open, Some("F8")), Err(Conflict));
        assert_eq!(source.set_command_key(&restored, disabled.snapshot().unwrap().override_key()), Ok(Saved));
        assert_eq!(f.latest(&restored).snapshot().unwrap().override_key(), Some(""));
        assert_eq!(empty.snapshot().unwrap().default_key(), None);
        assert_eq!(source.set_command_key(empty, Some("")), Ok(Saved));
        let off = f.latest(empty);
        assert_eq!(empty.row(), off.row());
        assert_eq!(off.snapshot().unwrap().override_key(), Some(""));
        assert_eq!(source.set_command_key(&off, None), Ok(Saved));
        assert_eq!(f.latest(&off).snapshot().unwrap().override_key(), None);
        f.kernel.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn builtins_and_two_windows_keep_the_full_identity_of_the_holder() {
    let f = Fixture::new();
    f.install(A, Rust, COMMANDS).await;
    f.install(B, Node, COMMANDS).await;
    let usual = if cfg!(target_os = "macos") { "Command+Return" } else { "Control+Return" };
    let own = island_keys::commands().remove(0).with_key(Some(usual.into()));
    f.kernel.set_own_commands(island_keys::OWNER, vec![own.clone()]);
    let left = f.keys();
    let right = f.keys();
    assert!(left.rows()[0].is_builtin());
    assert_eq!(left.rows()[0].snapshot(), Err(Unavailable));
    assert_eq!(left.rows()[0].row().hint, island_keys::hint(island_keys::OWNER, OPEN));
    let a = find(&left, A, OPEN);
    let b = find(&right, B, OPEN);
    assert_eq!(a.row().held_by.as_ref(), Some(&own.title));
    let occupied = |plugin: &str| KeyError::Occupied { plugin: plugin.into(), command: OPEN.into() };
    assert_eq!(f.desk.set_command_key(a, Some(usual)), Err(occupied(island_keys::OWNER)));
    let manual = " option + Control + f07 ";
    assert_eq!(f.desk.set_command_key(a, Some(manual)), Ok(Saved));
    assert_eq!(f.desk.set_command_key(b, Some("Ctrl+Alt+F7")), Err(occupied(A)));
    assert_eq!(f.latest(a).snapshot().unwrap().override_key(), Some(manual));
    assert_eq!(f.desk.set_command_key(&f.latest(a), None), Err(occupied(island_keys::OWNER)));
    f.kernel.set_own_commands(A, vec![own]);
    let (mut fresh, switches, ambiguous) = f.desk.fresh_facts_with_commands();
    assert_eq!(f.desk.set_command_key(a, Some("F9")), Err(Unavailable));
    f.kernel.set_own_commands(island_keys::OWNER, Vec::new());
    let changed = pair(&mut fresh, &switches, &f.kernel.key_snapshots(), f.kernel.plugins_with_switches(), &[]);
    for batch in [ambiguous, changed] {
        let collisions: Vec<_> = batch.rows().iter()
            .filter(|key| key.row().plugin == A && key.row().id == OPEN)
            .collect();
        assert_eq!(collisions.len(), 2);
        for key in collisions {
            assert!(!key.is_builtin());
            assert_eq!(f.desk.set_command_key(key, Some("F9")), Err(Unavailable));
        }
        assert!(find(&batch, A, "list").snapshot().is_ok());
    }
    f.kernel.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn an_identical_reinstall_cannot_renew_a_card_or_confirm_a_late_save() {
    let f = Fixture::new();
    f.install(A, Node, COMMANDS).await;
    let (mut fresh, switches, keys) = f.desk.fresh_facts_with_commands();
    let original = find(&keys, A, OPEN);
    let installed = switches.for_card(fresh.facts.card(A).unwrap()).unwrap();
    let result = f.desk.set_command_key(original, Some("F8"));
    f.install(A, Node, COMMANDS).await;
    let mixed = pair(&mut fresh, &switches, &f.kernel.key_snapshots(), f.kernel.plugins_with_switches(), &[]);
    assert_eq!(find(&mixed, A, OPEN).snapshot(), Err(Conflict));
    let latest = f.keys();
    assert_eq!(result, Ok(Saved));
    assert_eq!(latest.current_for(original), Err(Conflict));
    assert!(matches!(latest.for_plugin(installed), Err(Conflict)));
    assert_eq!(f.desk.set_command_key(original, Some("F8")), Err(Conflict));
    let replacement = find(&latest, A, OPEN);
    f.install(A, Rust, COMMANDS).await;
    assert_eq!(f.desk.set_command_key(replacement, None), Err(Conflict));
    let rust = f.keys();
    let current = find(&rust, A, OPEN);
    f.kernel.uninstall(A, true).await.unwrap();
    assert_eq!(f.keys().current_for(current), Err(Unavailable));
    assert_eq!(f.desk.set_command_key(current, Some("")), Err(Unavailable));
    f.kernel.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn no_authority_is_different_from_no_commands_and_never_uses_the_old_setter() {
    let f = Fixture::new();
    let empty = f.keys();
    assert!(empty.available() && empty.rows().is_empty());
    let early = Desk::new(Preferences::open(f.home.path().join("early.json")).0);
    assert!(!early.fresh_facts_with_commands().2.available());
    f.install(A, Node, COMMANDS).await;
    let (fresh, _, keys) = f.desk.fresh_facts_with_commands();
    let open = find(&keys, A, OPEN);
    let told = Told::default();
    *lock(&told.facts) = fresh.facts;
    let (_, _, read_only) = told.fresh_facts_with_commands();
    assert!(!read_only.available());
    let preview = find(&read_only, A, OPEN);
    assert_eq!(preview.row(), open.row());
    assert_eq!(preview.snapshot(), Err(Unavailable));
    assert_eq!(early.set_command_key(open, Some("F6")), Err(Unavailable));
    assert_eq!(told.set_command_key(open, Some("F6")), Err(Unavailable));
    assert_eq!(f.desk.set_command_key(preview, Some("F6")), Err(Unavailable));
    assert!(told.take().is_empty());
    assert_eq!(f.desk.set_command_key(open, Some("Ctrl++")), Err(KeyError::Invalid));
    let backup = f.kernel.prepare_backup().await.unwrap().unwrap();
    assert_eq!(f.desk.set_command_key(open, Some("F6")), Err(Busy));
    drop(backup);
    let path = f.home.path().join("engine/keys.json");
    fs::create_dir(&path).unwrap();
    assert_eq!(f.desk.set_command_key(open, Some("F6")), Err(KeyError::SaveFailed));
    fs::remove_dir(path).unwrap();
    assert_eq!(f.latest(open).snapshot().unwrap().override_key(), None);
    f.kernel.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_field_change_does_not_invalidate_a_command_or_get_overwritten() {
    let f = Fixture::new();
    let field = r#"settings = [{ key = "name", kind = "text", default = "", title = { zh = "名字", en = "Name" } }]"#;
    f.install(A, Rust, &format!("{COMMANDS}{field}")).await;
    f.install(B, Node, field).await;
    let (fresh, switches, keys) = f.desk.fresh_facts_with_commands();
    assert_eq!(fresh.snapshots[A].as_ref().unwrap().values()["name"], "");
    let b = switches.for_card(fresh.facts.card(B).unwrap()).unwrap();
    assert_eq!(keys.for_plugin(b).unwrap().count(), 0);
    let before = find(&keys, A, OPEN);
    f.kernel.set(A, "name", Some("after".into())).unwrap();
    assert_eq!(f.desk.set_command_key(before, Some("F2")), Ok(Saved));
    let (new, next, latest) = f.desk.fresh_facts_with_commands();
    assert_eq!(new.snapshots[A].as_ref().unwrap().values()["name"], "after");
    assert!(next.current_for(b).unwrap().saved_on());
    assert_eq!(latest.current_for(before).unwrap().row().key, "F2");
    f.kernel.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn missing_or_blocked_owners_cannot_authorize_even_a_matching_command() {
    let f = Fixture::new();
    f.install(A, Rust, COMMANDS).await;
    let (mut fresh, switches, initial) = f.desk.fresh_facts_with_commands();
    let shown = find(&initial, A, OPEN);
    let captured = f.kernel.key_snapshots();
    for (status, reason) in [
        (Status::Updating, Busy),
        (Status::Broken { why: String::new() }, Unavailable),
    ] {
        let mut latest = f.kernel.plugins_with_switches();
        latest[0].0.status = status;
        let batch = pair(&mut fresh, &switches, &captured, latest, &[]);
        assert_eq!(batch.current_for(shown), Err(reason.clone()));
        assert_eq!(f.desk.set_command_key(find(&batch, A, OPEN), Some("F4")), Err(reason));
    }
    let unknown = pair(&mut fresh, &Default::default(), &captured, f.kernel.plugins_with_switches(), &[]);
    assert_eq!(find(&unknown, A, OPEN).snapshot(), Err(Unavailable));
    let skipped = pair(&mut fresh, &switches, &[], f.kernel.plugins_with_switches(), &[]);
    assert_eq!(find(&skipped, A, OPEN).snapshot(), Err(Unavailable));
    let gone = pair(&mut fresh, &switches, &captured, Vec::new(), &[]);
    assert_eq!(find(&gone, A, OPEN).snapshot(), Err(Unavailable));
    assert_eq!(f.latest(shown).snapshot().unwrap().override_key(), None);
    f.kernel.close().await;
}
