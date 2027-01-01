mod incident;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    time::Duration,
};

use fuyu_api::{
    Inbound, Outbound,
    PluginRuntime::{self, Node, Rust},
    Ready, raw, read_batch,
};
use tokio::{sync::Notify, time::timeout};

use crate::{
    Hears, Kernel, Launch, Launching, News, Options, Patience, Runner, Running, Source, Status,
    SwitchAction::{self, Disable, Enable, Retry},
    SwitchError::{
        self, Busy, Conflict, NotInstalled, Paused, Revoked, SaveFailed, Unavailable, UserDisabled,
    },
    SwitchOutcome::{self, Disabled, DisabledCleanupFailed, Enabled, Unchanged},
    SwitchReason, SwitchSnapshot,
    SwitchStart::{NotNeeded, Requested, RuntimeBlocked},
    Which, Why, lock,
};

const ID: &str = "@example/clock";
const WAIT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Host {
    node: AtomicBool,
    probes: AtomicUsize,
    launches: AtomicUsize,
    running: Notify,
    updates: AtomicUsize,
}

impl Runner for Host {
    fn available(&self, runtime: PluginRuntime) -> bool {
        self.probes.fetch_add(1, SeqCst);
        runtime == Rust || self.node.load(SeqCst)
    }

    fn launch(&self, _: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        self.launches.fetch_add(1, SeqCst);
        Box::pin(async move { Ok(Arc::new(Instance(hears)) as Arc<dyn Running>) })
    }
}

struct Instance(Arc<dyn Hears>);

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

struct World {
    home: tempfile::TempDir,
    host: Arc<Host>,
    kernel: Kernel,
}

impl World {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let host = Arc::new(Host::default());
        let kernel = Self::open(home.path(), &host);
        Self { home, host, kernel }
    }

    fn open(home: &Path, host: &Arc<Host>) -> Kernel {
        let news = Arc::clone(host);
        Kernel::new(Options {
            home: home.to_owned(),
            runner: host.clone(),
            tells: Arc::new(move |message| match message {
                News::Status { status: Status::Running, .. } => news.running.notify_one(),
                News::Plugins => {
                    news.updates.fetch_add(1, SeqCst);
                }
                _ => {}
            }),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Default::default(),
            runtime: tokio::runtime::Handle::current(),
        })
    }

    async fn reopen(&mut self, which: Which) {
        self.kernel.close().await;
        self.kernel = Self::open(self.home.path(), &self.host);
        self.kernel.start(which).await;
    }

    fn package(&self, runtime: PluginRuntime, version: &str, more: &str) -> PathBuf {
        let folder = self.home.path().join("fixtures").join(runtime.as_str());
        fs::create_dir_all(&folder).unwrap();
        let code = if runtime == Node { "plugin.mjs" } else { "plugin.wasm" };
        fs::write(folder.join(code), "clock").unwrap();
        let text = format!(
            r#"
id = "{ID}"
runtime = "{}"
version = "{version}"
license = "MIT"
icon = "clock"
title = {{ zh = "钟", en = "Clock" }}
summary = {{ zh = "", en = "" }}
{more}
"#,
            runtime.as_str()
        );
        fs::write(folder.join("plugin.toml"), text).unwrap();
        folder
    }

    async fn install(&self, runtime: PluginRuntime, off: bool) {
        let folder = self.package(runtime, "1.0", "");
        self.kernel.install_local(folder, Source::File, Patience::User, off).await.unwrap();
    }

    fn snapshot(&self) -> SwitchSnapshot {
        let (plugin, snapshot) = self.kernel.plugins_with_switches().pop().unwrap();
        assert_eq!(snapshot.id(), &*plugin.id);
        snapshot
    }

    async fn apply(
        &self,
        snapshot: &SwitchSnapshot,
        action: SwitchAction,
    ) -> Result<SwitchOutcome, SwitchError> {
        self.kernel.apply_plugin_switch(snapshot, action).await
    }

    async fn running(&self, count: usize) {
        timeout(WAIT, self.host.running.notified()).await.unwrap();
        assert_eq!(self.kernel.status(ID), Some(Status::Running));
        assert_eq!(self.host.launches.load(SeqCst), count);
    }

    fn roster(&self) -> PathBuf {
        self.home.path().join("roster.json")
    }

    fn saved_off(&self) -> serde_json::Value {
        let json: serde_json::Value = serde_json::from_slice(&fs::read(self.roster()).unwrap()).unwrap();
        json["plugins"][ID]["off"].clone()
    }

    fn mark(&self) -> (Vec<u8>, usize, usize) {
        let mut bytes = fs::read(self.roster()).unwrap();
        bytes.extend_from_slice(b"  \n");
        fs::write(self.roster(), &bytes).unwrap();
        (bytes, self.host.probes.load(SeqCst), self.host.updates.load(SeqCst))
    }

    fn untouched(&self, before: (Vec<u8>, usize, usize)) {
        assert_eq!(fs::read(self.roster()).unwrap(), before.0);
        assert_eq!(self.host.probes.load(SeqCst), before.1);
        assert_eq!(self.host.updates.load(SeqCst), before.2);
    }
}

#[tokio::test]
async fn two_windows_cannot_repeat_or_reverse_the_first_click_without_refreshing() {
    for runtime in [Rust, Node] {
        let world = World::new();
        world.host.node.store(true, SeqCst);
        world.install(runtime, true).await;
        let first = world.snapshot();
        let other = world.snapshot();
        assert_eq!(first, other);
        assert!(!first.saved_on() && !first.can_retry());
        assert_eq!(first.off(), Some(SwitchReason::User));
        assert!(world.kernel.plugins()[0].manifest.as_ref().unwrap().settings.is_empty());
        assert_eq!(world.host.probes.load(SeqCst), 0);
        let before = world.mark();
        assert_eq!(world.apply(&first, Disable).await, Ok(Unchanged));
        assert_eq!(world.apply(&first, Retry).await, Err(UserDisabled));
        world.untouched(before);

        world.kernel.set_locale("en");
        assert_eq!(first, world.snapshot());
        assert_eq!(world.apply(&first, Enable).await, Ok(Enabled { written: true, start: Requested }));
        world.running(1).await;
        assert!(world.saved_off().is_null());
        let on = world.snapshot();
        assert!(on.saved_on() && first.same_installation(&on));
        let before = world.mark();
        assert_eq!(world.apply(&other, Enable).await, Err(Conflict));
        assert_eq!(world.apply(&other, Disable).await, Err(Conflict));
        assert_eq!(world.apply(&on, Enable).await, Ok(Unchanged));
        assert_eq!(world.apply(&on, Retry).await, Ok(Unchanged));
        world.untouched(before);

        let other = world.snapshot();
        let (a, b) = tokio::join!(world.apply(&on, Disable), world.apply(&other, Disable));
        assert!(matches!((a, b), (Ok(Disabled), Err(Conflict)) | (Err(Conflict), Ok(Disabled))));
        assert_eq!(world.saved_off(), "user");
        let before = world.mark();
        assert_eq!(world.apply(&on, Enable).await, Err(Conflict));
        assert_eq!(world.host.launches.load(SeqCst), 1);
        world.untouched(before);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn replacing_even_the_same_version_or_reinstalling_invalidates_every_old_action() {
    let world = World::new();
    world.install(Rust, true).await;
    for runtime in [Rust, Node] {
        let (plugin, old) = world.kernel.plugins_with_switches().pop().unwrap();
        let owner = Arc::downgrade(&lock(&world.kernel.0.book).packages[ID]);
        world.install(runtime, true).await;
        let (next, fresh) = world.kernel.plugins_with_switches().pop().unwrap();
        assert_eq!(plugin.version, next.version);
        assert_eq!(plugin.since, next.since);
        assert_eq!(plugin.status, next.status);
        assert!(owner.upgrade().is_none());
        assert!(!old.same_installation(&fresh));
        let before = world.mark();
        for action in [Enable, Disable, Retry] {
            assert_eq!(world.apply(&old, action).await, Err(Conflict));
        }
        world.untouched(before);
    }
    let old = world.snapshot();
    world.kernel.uninstall(ID, true).await.unwrap();
    let before = world.mark();
    assert!(world.kernel.plugins_with_switches().is_empty());
    assert_eq!(world.apply(&old, Enable).await, Err(NotInstalled));
    assert!(world.kernel.status(ID).is_none());
    world.untouched(before);
    world.install(Node, true).await;
    assert!(!old.same_installation(&world.snapshot()));
    let before = world.mark();
    assert_eq!(world.apply(&old, Enable).await, Err(Conflict));
    world.untouched(before);
    assert_eq!(world.host.launches.load(SeqCst), 0);
    world.kernel.close().await;
}

#[tokio::test]
async fn missing_node_is_a_saved_choice_and_recovery_does_not_rewrite_it() {
    let world = World::new();
    world.install(Node, true).await;
    let off = world.snapshot();
    assert_eq!(world.apply(&off, Enable).await, Ok(Enabled { written: true, start: RuntimeBlocked }));
    let broken = world.snapshot();
    assert!(broken.saved_on() && broken.can_retry() && broken.runtime_blocked());
    assert!(world.saved_off().is_null());
    let before = world.mark();
    assert_eq!(world.apply(&broken, Enable).await, Ok(Unchanged));
    world.untouched(before);
    assert_eq!(world.apply(&broken, Disable).await, Ok(Disabled));
    assert_eq!(world.saved_off(), "user");
    let before = world.mark();
    assert_eq!(world.apply(&broken, Retry).await, Err(Conflict));
    assert_eq!(world.apply(&world.snapshot(), Retry).await, Err(UserDisabled));
    world.untouched(before);
    assert_eq!(world.host.launches.load(SeqCst), 0);

    assert_eq!(
        world.apply(&world.snapshot(), Enable).await,
        Ok(Enabled { written: true, start: RuntimeBlocked })
    );
    let broken = world.snapshot();
    let (bytes, _, _) = world.mark();
    assert_eq!(world.apply(&broken, Retry).await, Ok(Enabled { written: false, start: RuntimeBlocked }));
    assert_eq!(world.host.launches.load(SeqCst), 0);
    world.host.node.store(true, SeqCst);
    let first = world.snapshot();
    let second = world.snapshot();
    let (a, b) = tokio::join!(world.apply(&first, Retry), world.apply(&second, Retry));
    let requested = Ok(Enabled { written: false, start: Requested });
    assert!((a, b) == (requested, Err(Conflict)) || (b, a) == (requested, Err(Conflict)));
    world.running(1).await;
    assert_eq!(fs::read(world.roster()).unwrap(), bytes);
    assert_eq!(world.apply(&broken, Retry).await, Err(Conflict));
    assert!(!world.snapshot().runtime_blocked());
    world.kernel.close().await;
}

#[tokio::test]
async fn the_gate_is_taken_on_the_original_unit_and_rechecks_the_package() {
    for action in [Enable, Disable, Retry] {
        let world = World::new();
        world.install(Node, action == Enable).await;
        let old = world.snapshot();
        let before = world.mark();
        let gate = lock(&world.kernel.0.book).units[ID].gate.clone();
        let held = gate.lock_owned().await;
        let replace = async {
            while world.kernel.0.changes.try_write().is_ok() {
                tokio::task::yield_now().await;
            }
            {
                let mut book = world.kernel.0.book.try_lock().unwrap();
                let package = book.packages.get_mut(ID).unwrap();
                *package = Arc::new((**package).clone());
            }
            drop(held);
        };
        let (result, ()) =
            timeout(WAIT, async { tokio::join!(world.apply(&old, action), replace) }).await.unwrap();
        assert_eq!(result, Err(Conflict));
        assert!(!old.same_installation(&world.snapshot()));
        world.untouched(before);
        assert_eq!(world.host.launches.load(SeqCst), 0);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn release_cannot_authorize_a_different_package_channel_reason_or_recovered_plugin() {
    use crate::unit::Msg;
    use tokio::sync::mpsc;

    for change in ["package", "channel", "reason", "user", "restored"] {
        let world = World::new();
        world.install(Node, false).await;
        if change != "restored" {
            world.kernel.turn_off(ID, Why::Faults { detail: "old".into() }).await.unwrap();
        }
        let (tx, mut rx) = mpsc::unbounded_channel();
        let original = {
            let mut book = lock(&world.kernel.0.book);
            std::mem::replace(&mut book.units.get_mut(ID).unwrap().tx, tx)
        };
        let old = world.snapshot();
        assert!(old.can_retry());
        let before = world.mark();
        let change_during_release = async {
            let Some(Msg::Released(done)) = rx.recv().await else { panic!("没有等待释放") };
            {
                let mut book = world.kernel.0.book.try_lock().unwrap();
                match change {
                    "package" => {
                        let package = book.packages.get_mut(ID).unwrap();
                        *package = Arc::new((**package).clone());
                    }
                    "channel" => book.units.get_mut(ID).unwrap().tx = original.clone(),
                    "reason" => {
                        let new = Why::Faults { detail: "new".into() };
                        book.roster.plugins.get_mut(ID).unwrap().off = Some(new);
                    }
                    "user" => book.roster.plugins.get_mut(ID).unwrap().off = Some(Why::User),
                    "restored" => *lock(&book.units[ID].status) = Status::Running,
                    _ => unreachable!(),
                }
            }
            done.send(Ok(())).unwrap();
        };
        let (result, ()) =
            timeout(WAIT, async { tokio::join!(world.apply(&old, Retry), change_during_release) })
                .await
                .unwrap();
        assert_eq!(result, Err(Conflict), "{change}");
        assert!(rx.try_recv().is_err());
        world.untouched(before);
        lock(&world.kernel.0.book).units.get_mut(ID).unwrap().tx = original;
        assert_eq!(world.host.launches.load(SeqCst), 0);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn missing_manifest_allows_disable_and_only_the_matching_repair() {
    for runtime in [Rust, Node] {
        let mut world = World::new();
        world.host.node.store(true, SeqCst);
        world.install(runtime, false).await;
        world.running(1).await;
        let manifest = world.kernel.plugins()[0].folder.join("plugin.toml");
        let good = fs::read_to_string(&manifest).unwrap();
        fs::remove_file(&manifest).unwrap();
        world.reopen(Which::All).await;
        let old = world.snapshot();
        assert!(old.saved_on() && old.can_retry());
        assert!(old.same_installation(&world.snapshot()));
        assert!(world.kernel.plugins()[0].manifest.is_none());
        let before = world.mark();
        assert_eq!(world.apply(&old, Retry).await, Err(SwitchError::ReadFailed));
        fs::write(&manifest, good.replace("1.0", "1.1")).unwrap();
        assert_eq!(world.apply(&old, Retry).await, Err(Conflict));
        assert!(world.kernel.plugins()[0].manifest.is_none());
        world.untouched(before);

        assert_eq!(world.apply(&old, Disable).await, Ok(Disabled));
        let off = world.snapshot();
        assert!(old.same_installation(&off));
        assert_eq!(world.saved_off(), "user");
        fs::write(&manifest, &good).unwrap();
        let before = world.mark();
        assert_eq!(world.apply(&old, Retry).await, Err(Conflict));
        assert_eq!(world.apply(&off, Retry).await, Err(UserDisabled));
        world.untouched(before);
        assert_eq!(world.apply(&off, Enable).await, Ok(Enabled { written: true, start: Requested }));
        world.running(2).await;
        assert!(world.kernel.plugins()[0].manifest.is_some());
        assert!(!old.same_installation(&world.snapshot()));
        assert_eq!(world.apply(&old, Disable).await, Err(Conflict));
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn missing_manifest_retry_keeps_the_roster_and_rejects_a_different_location() {
    let mut world = World::new();
    world.install(Rust, false).await;
    world.running(1).await;
    let manifest = world.kernel.plugins()[0].folder.join("plugin.toml");
    let good = fs::read(&manifest).unwrap();
    fs::remove_file(&manifest).unwrap();
    world.reopen(Which::All).await;
    let old = world.snapshot();
    let before = world.mark();
    let original = {
        let mut book = lock(&world.kernel.0.book);
        let entry = book.roster.plugins.get_mut(ID).unwrap();
        std::mem::replace(&mut entry.folder, "different".into())
    };
    assert!(!old.same_installation(&world.snapshot()));
    assert_eq!(world.apply(&old, Disable).await, Err(Conflict));
    assert_eq!(world.apply(&old, Retry).await, Err(Conflict));
    world.untouched(before);
    lock(&world.kernel.0.book).roster.plugins.get_mut(ID).unwrap().folder = original;
    fs::write(&manifest, good).unwrap();
    let (bytes, _, _) = world.mark();
    assert_eq!(world.apply(&old, Retry).await, Ok(Enabled { written: false, start: Requested }));
    world.running(2).await;
    assert_eq!(fs::read(world.roster()).unwrap(), bytes);
    world.kernel.close().await;
}

#[tokio::test]
async fn save_failure_has_no_runtime_effect_and_failed_cleanup_keeps_the_user_choice() {
    let world = World::new();
    world.install(Rust, true).await;
    let before = world.snapshot();
    let blocked = Arc::new(AtomicBool::new(true));
    let check = Arc::clone(&blocked);
    world
        .kernel
        .system_with_result(
            "timer",
            move |_| {
                if check.load(SeqCst) { Err("private failure".into()) } else { Ok(()) }
            },
            |_| Ok(()),
        )
        .unwrap();
    let roster = world.roster();
    let saved = fs::read(&roster).unwrap();
    fs::remove_file(&roster).unwrap();
    fs::create_dir(&roster).unwrap();
    assert_eq!(world.apply(&before, Enable).await, Err(SaveFailed));
    assert_eq!(world.snapshot(), before);
    assert_eq!(world.host.probes.load(SeqCst), 0);
    fs::remove_dir(&roster).unwrap();
    fs::write(&roster, saved).unwrap();
    assert_eq!(world.apply(&before, Enable).await, Ok(Enabled { written: true, start: Requested }));
    world.running(1).await;

    let on = world.snapshot();
    let saved = fs::read(&roster).unwrap();
    fs::remove_file(&roster).unwrap();
    fs::create_dir(&roster).unwrap();
    assert_eq!(world.apply(&on, Disable).await, Err(SaveFailed));
    assert_eq!(world.kernel.status(ID), Some(Status::Running));
    assert!(world.snapshot().saved_on());
    fs::remove_dir(&roster).unwrap();
    fs::write(&roster, saved).unwrap();
    assert_eq!(world.apply(&on, Disable).await, Ok(DisabledCleanupFailed));
    assert_eq!(world.saved_off(), "user");
    let failed = world.snapshot();
    assert_eq!(failed.off(), Some(SwitchReason::User));
    assert!(!failed.saved_on() && !failed.can_retry());
    assert!(matches!(world.kernel.status(ID), Some(Status::Broken { .. })));
    assert!(!format!("{failed:?}").contains("private failure"));
    let before = world.mark();
    assert_eq!(world.apply(&failed, Retry).await, Err(UserDisabled));
    assert_eq!(world.apply(&failed, Enable).await, Err(SwitchError::ReleaseFailed));
    assert_eq!(world.host.launches.load(SeqCst), 1);
    world.untouched(before);
    blocked.store(false, SeqCst);
    assert_eq!(world.apply(&failed, Enable).await, Ok(Enabled { written: true, start: Requested }));
    world.running(2).await;
    world.kernel.close().await;
}

#[tokio::test]
async fn faults_can_be_retried_but_revocation_and_a_hunt_cannot_be_overridden() {
    let world = World::new();
    world.install(Rust, false).await;
    world.running(1).await;
    let why = Why::Faults { detail: "private failure".into() };
    world.kernel.turn_off(ID, why).await.unwrap();
    let fault = world.snapshot();
    assert_eq!(fault.off(), Some(SwitchReason::Faults));
    assert!(fault.can_retry() && !fault.saved_on());
    let debug = format!("{fault:?}");
    assert!(!debug.contains("private failure") && !debug.contains("packages"));
    assert_eq!(world.apply(&fault, Retry).await, Ok(Enabled { written: true, start: Requested }));
    world.running(2).await;
    assert!(world.saved_off().is_null());

    world.kernel.begin_hunt().await.unwrap();
    let paused = world.snapshot();
    assert!(paused.saved_on() && paused.hunted() && paused.paused() && !paused.can_retry());
    let before = world.mark();
    assert_eq!(world.apply(&paused, Enable).await, Err(Paused));
    assert_eq!(world.apply(&paused, Retry).await, Err(Paused));
    world.untouched(before);
    world.kernel.end_hunt().await.unwrap();
    world.running(3).await;
    let why = Why::Revoked { detail: "private notice".into() };
    world.kernel.turn_off(ID, why).await.unwrap();
    let revoked = world.snapshot();
    assert_eq!(revoked.off(), Some(SwitchReason::Revoked));
    let before = world.mark();
    for action in [Enable, Retry, Disable] {
        assert_eq!(world.apply(&revoked, action).await, Err(Revoked));
    }
    world.untouched(before);
    world.kernel.no_longer_revoked(ID).await.unwrap();
    world.running(4).await;
    world.kernel.close().await;
}

#[tokio::test]
async fn explicit_enable_can_resume_safe_mode_and_reports_an_unmet_start_condition() {
    let mut world = World::new();
    let folder = world.package(
        Rust,
        "1.0",
        r#"
start_if = "setting:place"
settings = [{ key = "place", kind = "folder", title = { zh = "目录", en = "Folder" }, default = "" }]
"#,
    );
    world.kernel.install_off(folder, false, Patience::User).await.unwrap();
    assert_eq!(world.apply(&world.snapshot(), Enable).await, Ok(Enabled { written: true, start: NotNeeded }));
    assert_eq!(world.kernel.status(ID), Some(Status::NotNeeded));
    world.reopen(Which::Nothing).await;
    let paused = world.snapshot();
    assert!(paused.saved_on() && paused.paused() && !paused.hunted());
    let (bytes, _, _) = world.mark();
    assert_eq!(world.apply(&paused, Retry).await, Err(Paused));
    assert_eq!(world.apply(&paused, Enable).await, Ok(Enabled { written: false, start: NotNeeded }));
    assert!(!world.snapshot().paused());
    assert_eq!(fs::read(world.roster()).unwrap(), bytes);
    assert_eq!(world.host.launches.load(SeqCst), 0);
    world.kernel.close().await;
}

#[tokio::test]
async fn backup_restore_or_missing_unit_never_creates_a_new_unit_or_writes() {
    let world = World::new();
    world.install(Rust, true).await;
    let old = world.snapshot();
    let before = world.mark();
    let backup = world.kernel.0.changes.try_write().unwrap();
    assert_eq!(world.apply(&old, Enable).await, Err(Busy));
    drop(backup);
    lock(&world.kernel.0.book).roster.plugins.get_mut(ID).unwrap().updating = Some("copy".into());
    let pending = world.snapshot();
    assert!(pending.update_pending());
    assert_eq!(world.apply(&old, Enable).await, Err(Busy));
    assert_eq!(world.apply(&pending, Disable).await, Err(Busy));
    let unit = {
        let mut book = lock(&world.kernel.0.book);
        book.roster.plugins.get_mut(ID).unwrap().updating = None;
        book.units.remove(ID).unwrap()
    };
    let missing = world.snapshot();
    assert_eq!(world.apply(&old, Enable).await, Err(Unavailable));
    assert_eq!(world.apply(&missing, Enable).await, Err(Unavailable));
    assert!(world.kernel.status(ID).is_none());
    lock(&world.kernel.0.book).units.insert(ID.into(), unit);
    assert_eq!(world.apply(&missing, Enable).await, Err(Unavailable));
    world.untouched(before);
    world.kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_stuck_gate_or_unanswered_release_does_not_hold_up_the_next_action() {
    use tokio::sync::mpsc;

    let world = World::new();
    world.install(Node, false).await;
    let gate = lock(&world.kernel.0.book).units[ID].gate.clone();
    let held = gate.lock_owned().await;
    let before = world.mark();
    assert_eq!(world.apply(&world.snapshot(), Disable).await, Err(Busy));
    drop(held);
    let (tx, rx) = mpsc::unbounded_channel();
    let original = {
        let mut book = lock(&world.kernel.0.book);
        std::mem::replace(&mut book.units.get_mut(ID).unwrap().tx, tx)
    };
    let old = world.snapshot();
    assert_eq!(world.apply(&old, Retry).await, Err(Unavailable));
    assert!(world.kernel.0.changes.try_write().is_ok());
    world.untouched(before);
    assert_eq!(world.apply(&old, Disable).await, Ok(DisabledCleanupFailed));
    assert_eq!(world.saved_off(), "user");
    drop(rx);
    let before = world.mark();
    assert_eq!(world.apply(&world.snapshot(), Enable).await, Err(Unavailable));
    world.untouched(before);
    lock(&world.kernel.0.book).units.get_mut(ID).unwrap().tx = original;
    assert_eq!(world.host.launches.load(SeqCst), 0);
    world.kernel.close().await;
}

#[tokio::test]
async fn startup_progress_and_throttling_do_not_invalidate_a_disable() {
    let world = World::new();
    world.install(Rust, false).await;
    world.running(1).await;
    let unit = lock(&world.kernel.0.book).units[ID].clone();
    *lock(&unit.status) = Status::Starting;
    let before = world.snapshot();
    *lock(&unit.status) = Status::Running;
    unit.slowed.store(true, SeqCst);
    assert_eq!(before, world.snapshot());
    assert_eq!(world.apply(&before, Disable).await, Ok(Disabled));
    assert_eq!(world.saved_off(), "user");
    assert_eq!(world.host.launches.load(SeqCst), 1);
    world.kernel.close().await;
}
