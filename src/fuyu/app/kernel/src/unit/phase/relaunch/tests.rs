mod lost;

use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
};

use fuyu_api::PluginRuntime::{self, Node, Rust};
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinHandle,
    time::{Duration, Instant, advance, timeout},
};

use super::super::fault::tests::controlled;
use crate::{
    Crowded, Ending, Patience, Refusal, Status,
    SwitchAction::{self, Disable, Enable, Retry},
    SwitchError,
    SwitchOutcome::{self, Disabled, DisabledCleanupFailed, Enabled},
    SwitchReason, SwitchSnapshot, SwitchStart, Why,
    fake::{World, crash, quiet},
    lock,
    unit::{Msg, Phase, Unit},
};

const ID: &str = "@sample/clock";
const OTHER: &str = "@other/clock";
const SECOND: Duration = Duration::from_secs(1);

type Receipt = JoinHandle<Result<SwitchOutcome, SwitchError>>;

#[derive(Default)]
struct Cleanup {
    ended: AtomicUsize,
    released: AtomicUsize,
    fail: AtomicBool,
}

struct Rig {
    world: World,
    unit: Unit,
    rx: mpsc::UnboundedReceiver<Msg>,
    cleanup: Arc<Cleanup>,
    runtime: PluginRuntime,
}

async fn receive(rx: &mut mpsc::UnboundedReceiver<Msg>) -> Msg {
    timeout(Duration::from_secs(5), rx.recv()).await.unwrap().unwrap()
}

async fn install(world: &World, runtime: PluginRuntime) {
    install_as(world, runtime, ID).await;
}

async fn install_as(world: &World, runtime: PluginRuntime, id: &str) {
    let more = format!("runtime = \"{}\"", runtime.as_str());
    let folder = world.package(id, "1.0.0", "quiet", &more);
    if runtime == Node {
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    world.kernel.install(folder, true, Patience::User).await.unwrap();
}

fn switch(world: &World, id: &str) -> SwitchSnapshot {
    world.kernel.plugins_with_switches().into_iter()
        .find_map(|(_, snapshot)| (snapshot.id() == id).then_some(snapshot))
        .unwrap()
}

fn saved(world: &World, id: &str) -> Option<Why> {
    let bytes = fs::read(world.inside("roster.json")).unwrap();
    let roster: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let entry = &roster["plugins"][id];
    assert!(entry.is_object());
    serde_json::from_value(entry["off"].clone()).unwrap()
}

async fn pending_disable(world: &World, rx: &mut mpsc::UnboundedReceiver<Msg>) -> (Msg, Receipt) {
    let before = switch(world, ID);
    let kernel = world.kernel.clone();
    let receipt = tokio::spawn(async move { kernel.apply_plugin_switch(&before, Disable).await });
    let off = receive(rx).await;
    assert!(matches!(off, Msg::Off { why: Some(Why::User), .. }));
    assert_eq!(saved(world, ID), Some(Why::User));
    assert!(!receipt.is_finished());
    (off, receipt)
}

impl Rig {
    async fn start(runtime: PluginRuntime) -> Self {
        Self::with_world(World::new(), runtime).await
    }

    async fn with_world(world: World, runtime: PluginRuntime) -> Self {
        let (unit, rx) = controlled(&world, ID);
        world.fakes.node.store(true, SeqCst);
        world.fakes.script("quiet", quiet);
        let cleanup = Arc::new(Cleanup::default());
        let ended = cleanup.clone();
        let released = cleanup.clone();
        world.kernel.system_with_result("clock", move |id| {
            if id == ID {
                released.released.fetch_add(1, SeqCst);
                if released.fail.load(SeqCst) {
                    return Err("release failed".into());
                }
            }
            Ok(())
        }, |ctx| {
            ctx.run_ended(move |id| {
                if id == ID {
                    ended.ended.fetch_add(1, SeqCst);
                }
            });
            Ok(())
        }).unwrap();
        install(&world, runtime).await;
        let mut rig = Self { world, unit, rx, cleanup, runtime };
        rig.consume_on().await;
        rig.counts(1, 1, 0, 0);
        rig.choice(None, false);
        rig
    }

    async fn consume_on(&mut self) {
        let on = receive(&mut self.rx).await;
        assert!(matches!(&on, Msg::On { package, .. } if package.manifest.runtime == self.runtime));
        self.unit.hear(on).await;
        self.finish_launch().await;
    }

    async fn finish_launch(&mut self) {
        let launched = receive(&mut self.rx).await;
        assert!(matches!(launched, Msg::Launched { run } if run == self.unit.run));
        self.unit.hear(launched).await;
        self.unit.pump();
        let answer = receive(&mut self.rx).await;
        assert!(matches!(answer, Msg::Answer { run, .. } if run == self.unit.run));
        self.unit.hear(answer).await;
        assert_eq!(self.world.kernel.status(ID), Some(Status::Running));
        assert_eq!(self.world.fakes.running(ID), 1);
    }

    fn counts(&self, run: u64, requests: usize, ended: usize, released: usize) {
        assert_eq!(self.unit.run, run);
        assert_eq!(self.world.fakes.launches.load(SeqCst), requests);
        assert_eq!(self.cleanup.ended.load(SeqCst), ended);
        assert_eq!(self.cleanup.released.load(SeqCst), released);
    }

    fn choice(&self, why: Option<Why>, retry: bool) {
        assert_eq!(saved(&self.world, ID), why);
        assert_eq!(lock(&self.unit.shared.book).roster.plugins[ID].off, why);
        let snapshot = switch(&self.world, ID);
        assert_eq!(snapshot.saved_on(), why.is_none());
        assert_eq!(snapshot.can_retry(), retry);
    }

    fn no_restart(&self) {
        assert!(self.unit.beginning.is_none() && self.unit.copy.is_none());
        assert!(!lock(&self.unit.shared.launched).contains_key(ID));
        assert_eq!(self.world.fakes.running(ID), 0);
        assert_ne!(self.world.kernel.status(ID), Some(Status::Starting));
        assert!(self.unit.next_deadline().is_none());
    }

    fn ended(&self) -> Msg {
        let ending = match self.runtime {
            Rust => crash().unwrap_err(),
            Node => Ending::ProcessLost { running: true, alone: true },
        };
        Msg::Ended { run: self.unit.run, ending }
    }

    fn disable_during_verification(&self) {
        let shared = Arc::downgrade(&self.unit.shared);
        self.world.kernel.verify_market_packages(move |_| {
            let shared = shared.upgrade().unwrap();
            assert!(lock(&shared.book).roster.change(|roster| roster.turn_off(ID, Why::User)).unwrap());
            None
        });
    }

    async fn recover(&mut self, fault: usize) {
        let run = self.unit.run;
        self.unit.hear(self.ended()).await;
        if fault == 2 {
            self.counts(run + 1, 2, 2, 0);
            assert_eq!(self.unit.next_deadline(), Some(Instant::now() + SECOND));
            self.choice(None, false);
            advance(SECOND).await;
            self.unit.tick().await;
        }
        self.finish_launch().await;
        self.counts(run + 2, fault + 1, fault, 0);
        self.choice(None, false);
    }

    async fn disable(&mut self) -> (Msg, Receipt) {
        let pending = pending_disable(&self.world, &mut self.rx).await;
        self.choice(Some(Why::User), false);
        pending
    }

    async fn enable(&mut self, action: SwitchAction) {
        let before = switch(&self.world, ID);
        let kernel = self.world.kernel.clone();
        let apply = kernel.apply_plugin_switch(&before, action);
        let release = async {
            let released = receive(&mut self.rx).await;
            assert!(matches!(released, Msg::Released(_)));
            self.unit.hear(released).await;
        };
        let (outcome, ()) = tokio::join!(apply, release);
        assert_eq!(outcome, Ok(Enabled { written: !before.saved_on(), start: SwitchStart::Requested }));
        self.consume_on().await;
        self.choice(None, false);
    }

    async fn close(mut self) {
        if self.unit.copy.is_some() {
            self.unit.end_run(false).await;
        }
        drop((self.rx, self.unit));
        self.world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn only_the_third_fault_disables_an_enabled_installation_and_allows_retry() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::start(runtime).await;
        rig.recover(1).await;
        rig.recover(2).await;
        rig.unit.hear(rig.ended()).await;
        let Some(Status::Off { why: Some(why @ Why::Faults { .. }) }) = rig.world.kernel.status(ID)
            else { panic!() };
        rig.choice(Some(why), true);
        rig.no_restart();
        rig.counts(6, 3, 3, 1);
        rig.enable(Retry).await;
        rig.counts(7, 4, 3, 1);
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn saved_disable_wins_before_off_and_during_stopping_at_each_fault_count() {
    for runtime in [Rust, Node] {
        for prior in 0..=2 {
            for stopping in [false, true] {
                let mut rig = Rig::start(runtime).await;
                for fault in 1..=prior {
                    rig.recover(fault).await;
                }
                let ended = rig.ended();
                let run = rig.unit.run;
                let requests = prior + 1;
                let (off, receipt) = rig.disable().await;
                if stopping {
                    rig.unit.hear(off).await;
                    assert!(matches!(rig.unit.phase, Phase::Stopping { .. }));
                    rig.unit.hear(ended).await;
                } else {
                    rig.unit.hear(ended).await;
                    rig.unit.tick().await;
                    rig.no_restart();
                    rig.counts(run + 1, requests, requests, usize::from(prior == 2));
                    rig.unit.hear(off).await;
                }
                assert_eq!(receipt.await.unwrap(), Ok(Disabled));
                let stopped = run + if stopping { 1 } else { 2 };
                rig.counts(stopped, requests, requests, 1);
                rig.choice(Some(Why::User), false);
                rig.no_restart();
                let choice = switch(&rig.world, ID);
                assert_eq!(choice.off(), Some(SwitchReason::User));
                assert_eq!(rig.world.kernel.apply_plugin_switch(&choice, Retry).await, Err(SwitchError::UserDisabled));
                rig.enable(Enable).await;
                rig.counts(stopped + 1, requests + 1, requests, 1);
                rig.close().await;
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_disable_write_keeps_recovery_but_a_failed_release_does_not() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::start(runtime).await;
        let before = switch(&rig.world, ID);
        let path = rig.world.inside("roster.json");
        let backup = rig.world.inside("original.json");
        fs::rename(&path, &backup).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(rig.world.kernel.apply_plugin_switch(&before, Disable).await, Err(SwitchError::SaveFailed));
        assert!(rig.rx.is_empty());
        assert_eq!(switch(&rig.world, ID), before);
        rig.unit.hear(rig.ended()).await;
        rig.finish_launch().await;
        rig.counts(3, 2, 1, 0);
        fs::remove_dir(&path).unwrap();
        fs::rename(backup, path).unwrap();
        rig.choice(None, false);
        rig.cleanup.fail.store(true, SeqCst);
        let (off, receipt) = rig.disable().await;
        rig.unit.hear(rig.ended()).await;
        rig.counts(4, 2, 2, 0);
        rig.unit.hear(off).await;
        assert_eq!(receipt.await.unwrap(), Ok(DisabledCleanupFailed));
        assert!(matches!(rig.world.kernel.status(ID), Some(Status::Broken { why }) if why.contains("release failed")));
        rig.choice(Some(Why::User), false);
        rig.counts(5, 2, 2, 1);
        rig.cleanup.fail.store(false, SeqCst);
        advance(SECOND).await;
        rig.unit.tick().await;
        rig.no_restart();
        rig.counts(5, 2, 2, 2);
        assert_eq!(rig.world.kernel.status(ID), Some(Status::Off { why: Some(Why::User) }));
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_second_fault_wait_checks_the_saved_switch_even_if_off_is_still_queued() {
    for runtime in [Rust, Node] {
        for queued in [true, false] {
            let mut rig = Rig::start(runtime).await;
            rig.recover(1).await;
            rig.unit.hear(rig.ended()).await;
            rig.counts(4, 2, 2, 0);
            assert_eq!(rig.unit.next_deadline(), Some(Instant::now() + SECOND));
            let (off, receipt) = rig.disable().await;
            if queued {
                advance(SECOND).await;
                rig.unit.tick().await;
                rig.counts(4, 2, 2, 0);
                rig.no_restart();
                rig.unit.hear(off).await;
            } else {
                rig.unit.hear(off).await;
                advance(SECOND).await;
                rig.unit.tick().await;
            }
            assert_eq!(receipt.await.unwrap(), Ok(Disabled));
            rig.counts(5, 2, 2, 1);
            rig.choice(Some(Why::User), false);
            rig.no_restart();
            rig.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn room_for_a_refused_recovery_does_not_override_disable() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::start(runtime).await;
        let (free, room) = oneshot::channel();
        lock(&rig.world.fakes.refuse).push(Refusal::Later {
            why: Crowded::SamePlugin,
            room: Box::pin(async move { room.await.unwrap() }),
        });
        rig.unit.hear(rig.ended()).await;
        let refused = receive(&mut rig.rx).await;
        assert!(matches!(refused, Msg::Launched { run: 3 }));
        rig.unit.hear(refused).await;
        rig.counts(3, 2, 1, 0);
        assert!(matches!(rig.world.kernel.status(ID), Some(Status::Waiting { .. })));
        let (off, receipt) = rig.disable().await;
        free.send(()).unwrap();
        let room = receive(&mut rig.rx).await;
        assert!(matches!(room, Msg::Room { run: 3 }));
        rig.unit.hear(room).await;
        rig.no_restart();
        rig.counts(3, 2, 1, 0);
        rig.unit.hear(off).await;
        assert_eq!(receipt.await.unwrap(), Ok(Disabled));
        rig.choice(Some(Why::User), false);
        rig.counts(4, 2, 1, 1);
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn disable_during_preparation_prevents_dispatch_but_an_existing_request_is_stopped_normally() {
    for runtime in [Rust, Node] {
        for dispatched in [false, true] {
            let mut rig = Rig::start(runtime).await;
            if !dispatched {
                rig.disable_during_verification();
            }
            rig.unit.hear(rig.ended()).await;
            let launched = receive(&mut rig.rx).await;
            assert!(matches!(launched, Msg::Launched { run: 3 }));
            if dispatched {
                rig.counts(3, 2, 1, 0);
                let (off, receipt) = rig.disable().await;
                rig.unit.hear(off).await;
                assert_eq!(receipt.await.unwrap(), Ok(Disabled));
                rig.unit.hear(launched).await;
                rig.counts(4, 2, 2, 1);
            } else {
                rig.unit.hear(launched).await;
                rig.counts(3, 1, 1, 0);
                rig.no_restart();
                let (done, receipt) = oneshot::channel();
                rig.unit.hear(Msg::Off { why: Some(Why::User), done }).await;
                assert_eq!(receipt.await.unwrap(), Ok(()));
                rig.counts(4, 1, 1, 1);
            }
            assert_eq!(rig.world.heard(ID, "\"start\""), 1);
            rig.choice(Some(Why::User), false);
            rig.no_restart();
            rig.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn saving_disable_while_the_delayed_cleanup_is_awaited_cancels_the_request() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::start(runtime).await;
        rig.recover(1).await;
        let (free, wait) = std::sync::mpsc::channel();
        let wait = std::sync::Mutex::new(wait);
        let cleaning = Arc::new(tokio::sync::Notify::new());
        let started = cleaning.clone();
        rig.world.kernel.system("pending", |_| {}, |ctx| {
            ctx.run_ended(move |_| {
                started.notify_one();
                let _ = lock(&wait).recv_timeout(Duration::from_secs(10));
            });
            Ok(())
        }).unwrap();
        let stop = rig.unit.shared.limits.stop;
        let ended = rig.ended();
        tokio::join!(rig.unit.hear(ended), async {
            cleaning.notified().await;
            advance(stop + SECOND).await;
        });
        assert!(rig.world.trouble("pending: cleanup timed out"));
        assert!(lock(&rig.unit.shared.systems).pending(ID));
        rig.counts(4, 2, 2, 0);
        advance(SECOND).await;
        let shared = rig.unit.shared.clone();
        let save = async {
            assert!(!lock(&shared.systems).pending(ID));
            let pending = pending_disable(&rig.world, &mut rig.rx).await;
            free.send(()).unwrap();
            pending
        };
        let ((), (off, receipt)) = tokio::join!(biased; rig.unit.tick(), save);
        rig.no_restart();
        rig.counts(4, 2, 2, 0);
        rig.unit.hear(off).await;
        assert_eq!(receipt.await.unwrap(), Ok(Disabled));
        rig.choice(Some(Why::User), false);
        rig.counts(5, 2, 2, 1);
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn replacing_the_package_or_the_channel_during_backoff_leaves_the_new_run_alone() {
    for runtime in [Rust, Node] {
        for channel in [false, true] {
            let mut rig = Rig::start(runtime).await;
            rig.recover(1).await;
            rig.unit.hear(rig.ended()).await;
            let before = switch(&rig.world, ID);
            let (tx, receiver) = mpsc::unbounded_channel();
            let shared = &rig.world.kernel.0;
            let current = {
                let mut book = lock(&shared.book);
                if channel {
                    book.units.get_mut(ID).unwrap().tx = tx;
                } else {
                    let same_version = Arc::new((*book.packages[ID]).clone());
                    book.packages.insert(ID.into(), same_version);
                }
                let status = &book.units[ID].status;
                *lock(status) = Status::Running;
                Arc::new(crate::copy::Run::new(book.packages[ID].clone(), status, 1))
            };
            lock(&shared.launched).insert(ID.into(), current.clone());
            assert!(!before.same_installation(&switch(&rig.world, ID)));
            advance(SECOND).await;
            rig.unit.tick().await;
            rig.counts(4, 2, 2, 0);
            assert!(rig.unit.next_deadline().is_none());
            assert!(rig.unit.beginning.is_none());
            assert!(Arc::ptr_eq(&current, &lock(&shared.launched)[ID]));
            assert_eq!(rig.world.kernel.status(ID), Some(Status::Running));
            rig.choice(None, false);
            drop(receiver);
            rig.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn old_events_after_same_version_reinstall_do_not_touch_either_running_plugin() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::start(runtime).await;
        rig.world.install(OTHER, "quiet", "").await;
        rig.world.up(OTHER).await;
        let other = switch(&rig.world, OTHER);
        let old = switch(&rig.world, ID);
        let ended = rig.ended();
        let (off, receipt) = rig.disable().await;
        rig.unit.hear(rig.ended()).await;
        rig.unit.hear(off).await;
        assert_eq!(receipt.await.unwrap(), Ok(Disabled));
        rig.counts(3, 2, 1, 1);
        let remove = rig.world.kernel.uninstall(ID, true);
        let deliver = async {
            let off = receive(&mut rig.rx).await;
            assert!(matches!(off, Msg::Off { why: None, .. }));
            rig.unit.hear(off).await;
        };
        let (removed, ()) = tokio::join!(remove, deliver);
        removed.unwrap();
        install(&rig.world, runtime).await;
        rig.world.up(ID).await;
        assert!(!old.same_installation(&switch(&rig.world, ID)));
        let current = lock(&rig.unit.shared.launched)[ID].clone();
        rig.unit.hear(ended).await;
        rig.unit.hear(Msg::Room { run: 1 }).await;
        rig.unit.tick().await;
        assert!(Arc::ptr_eq(&current, &lock(&rig.unit.shared.launched)[ID]));
        rig.counts(4, 3, 1, 1);
        rig.choice(None, false);
        assert_eq!(other, switch(&rig.world, OTHER));
        assert_eq!(saved(&rig.world, OTHER), None);
        assert_eq!(rig.world.kernel.status(OTHER), Some(Status::Running));
        assert_eq!(rig.world.heard(OTHER, "\"start\""), 1);
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn disable_while_waiting_for_the_old_copy_is_seen_after_end_run() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::start(runtime).await;
        let (stopping, stopped) = oneshot::channel();
        let (free, wait) = oneshot::channel();
        *lock(&rig.world.fakes.stopping) = Some(Box::pin(async move {
            stopping.send(()).unwrap();
            wait.await.unwrap();
        }));
        let ended = rig.ended();
        let save = async {
            stopped.await.unwrap();
            let pending = pending_disable(&rig.world, &mut rig.rx).await;
            free.send(()).unwrap();
            pending
        };
        let ((), (off, receipt)) = tokio::join!(rig.unit.hear(ended), save);
        rig.counts(2, 1, 1, 0);
        rig.no_restart();
        rig.unit.hear(off).await;
        assert_eq!(receipt.await.unwrap(), Ok(Disabled));
        rig.choice(Some(Why::User), false);
        rig.counts(3, 1, 1, 1);
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn an_expired_fault_window_does_not_turn_cancelled_preparation_into_a_retry() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::start(runtime).await;
        rig.recover(1).await;
        rig.unit.hear(rig.ended()).await;
        rig.disable_during_verification();
        advance(rig.unit.shared.limits.fault_window + SECOND).await;
        rig.unit.tick().await;
        let launched = receive(&mut rig.rx).await;
        rig.unit.hear(launched).await;
        rig.choice(Some(Why::User), false);
        rig.counts(5, 2, 2, 0);
        rig.no_restart();
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_hunt_blocks_recovery_before_the_pause_receipt_and_resumes_the_same_package() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::start(runtime).await;
        let kernel = rig.world.kernel.clone();
        let before = switch(&rig.world, ID);
        let deliver = async {
            let off = receive(&mut rig.rx).await;
            assert!(matches!(off, Msg::Off { why: Some(Why::Paused), .. }));
            let snapshot = switch(&rig.world, ID);
            assert!(snapshot.hunted() && !snapshot.paused());
            rig.unit.hear(rig.ended()).await;
            rig.counts(2, 1, 1, 0);
            rig.no_restart();
            rig.unit.hear(off).await;
        };
        let (hunt, ()) = tokio::join!(kernel.begin_hunt(), deliver);
        hunt.unwrap();
        rig.choice(None, false);
        assert!(switch(&rig.world, ID).paused());
        assert_eq!(kernel.status(ID), Some(Status::Off { why: Some(Why::Paused) }));
        let release = async {
            let released = receive(&mut rig.rx).await;
            assert!(matches!(released, Msg::Released(_)));
            rig.unit.hear(released).await;
        };
        let (ended, ()) = tokio::join!(kernel.end_hunt(), release);
        ended.unwrap();
        rig.consume_on().await;
        rig.counts(4, 2, 1, 1);
        assert_eq!(switch(&rig.world, ID), before);
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn pause_and_pending_replacement_cancel_the_deadline_without_blocking_enable_or_rollback() {
    for runtime in [Rust, Node] {
        for updating in [false, true] {
            let mut rig = Rig::start(runtime).await;
            rig.recover(1).await;
            rig.unit.hear(rig.ended()).await;
            {
                let mut book = lock(&rig.unit.shared.book);
                if updating {
                    book.roster.plugins.get_mut(ID).unwrap().updating = Some("before".into());
                } else {
                    book.roster.paused.insert(ID.into());
                }
            }
            advance(SECOND).await;
            rig.unit.tick().await;
            rig.no_restart();
            rig.choice(None, false);
            rig.counts(4, 2, 2, 0);
            if updating {
                assert_eq!(rig.world.kernel.status(ID), Some(Status::Updating));
                let package = Arc::new((**rig.unit.package.as_ref().unwrap()).clone());
                lock(&rig.world.fakes.refuse).push(Refusal::Failed("trial refused".into()));
                let (done, trial) = oneshot::channel();
                rig.unit.hear(Msg::Try { package, source: None, state: None, forgets: false, done }).await;
                let refused = receive(&mut rig.rx).await;
                rig.unit.hear(refused).await;
                assert!(trial.await.unwrap().is_err());
                rig.counts(6, 3, 2, 0);
                lock(&rig.unit.shared.book).roster.plugins.get_mut(ID).unwrap().updating = None;
                let (done, receipt) = oneshot::channel();
                let package = lock(&rig.unit.shared.book).packages.get(ID).cloned();
                rig.unit.hear(Msg::Back { package, state: None, restore: None, done }).await;
                receipt.await.unwrap();
                rig.finish_launch().await;
                rig.counts(8, 4, 2, 0);
            } else {
                assert_eq!(rig.world.kernel.status(ID), Some(Status::Off { why: Some(Why::Paused) }));
                rig.enable(Enable).await;
                rig.counts(5, 3, 2, 0);
            }
            rig.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn rest_and_close_keep_their_receipts_when_a_fault_ends_the_stopping_copy() {
    for runtime in [Rust, Node] {
        for close in [false, true] {
            let mut rig = Rig::start(runtime).await;
            let (done, receipt) = oneshot::channel();
            let stop = if close { Msg::Close { done } } else { Msg::Rest { patience: None, done } };
            rig.unit.hear(stop).await;
            rig.unit.tick().await;
            assert!(matches!(rig.unit.phase, Phase::Stopping { .. }));
            rig.unit.hear(rig.ended()).await;
            assert!(receipt.await.unwrap().is_none());
            assert!(matches!(rig.unit.phase, Phase::Resting));
            rig.no_restart();
            rig.counts(2, 1, 1, 0);
            rig.choice(None, false);
            rig.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_missing_node_runtime_still_supports_recovery_after_it_returns() {
    let mut rig = Rig::start(Node).await;
    rig.world.fakes.node.store(false, SeqCst);
    rig.unit.hear(rig.ended()).await;
    let unavailable = receive(&mut rig.rx).await;
    rig.unit.hear(unavailable).await;
    rig.no_restart();
    rig.counts(4, 1, 1, 1);
    rig.choice(None, true);
    assert!(switch(&rig.world, ID).runtime_blocked());
    rig.world.fakes.node.store(true, SeqCst);
    rig.enable(Retry).await;
    rig.counts(5, 2, 1, 1);
    rig.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_start_timeout_hands_back_pending_rest_without_another_tick() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::start(runtime).await;
        rig.unit.hear(rig.ended()).await;
        let launched = receive(&mut rig.rx).await;
        rig.unit.hear(launched).await;
        assert!(matches!(rig.unit.phase, Phase::Starting { .. }));
        let (done, mut receipt) = oneshot::channel();
        rig.unit.hear(Msg::Rest { patience: None, done }).await;
        rig.unit.tick().await;
        advance(rig.unit.shared.limits.start).await;
        rig.unit.tick().await;
        assert!(receipt.try_recv().unwrap().is_none());
        assert_eq!(rig.world.kernel.status(ID), Some(Status::Updating));
        rig.counts(4, 2, 2, 0);
        rig.no_restart();
        rig.choice(None, false);
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn memory_pressure_can_still_leave_the_same_package_idle_until_it_is_visible() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::start(runtime).await;
        rig.unit.hear(Msg::MemoryPressure(1)).await;
        assert!(matches!(rig.unit.phase, Phase::Stopping { .. }));
        rig.unit.hear(rig.ended()).await;
        assert_eq!(rig.world.kernel.status(ID), Some(Status::Idle));
        rig.counts(2, 1, 1, 0);
        rig.unit.hear(Msg::Visible { surface: fuyu_api::Surface::page("clock"), visible: true }).await;
        rig.finish_launch().await;
        rig.counts(3, 2, 1, 0);
        rig.choice(None, false);
        rig.close().await;
    }
}
