use std::{fs, sync::{Arc, atomic::{AtomicBool, Ordering::SeqCst}}};

use fuyu_api::PluginRuntime::{self, Node, Rust};
use tokio::{sync::mpsc, time::timeout};

use super::{
    Conflict, Disable, Disabled, Enable, Enabled, ID, News, Patience, Requested, Retry, RuntimeBlocked,
    SaveFailed, Status, SwitchError, SwitchOutcome, SwitchSnapshot, WAIT, Why, lock,
};
use crate::{Limits, Refusal, fake::{World, crash, plain, quick, quiet}, unit::Msg};

const OTHER: &str = "@example/other";

fn scene(node: bool) -> World {
    let world = World::with(Limits { faults: 1, ..quick() });
    world.fakes.node.store(node, SeqCst);
    world.fakes.script("clock", quiet);
    world
}

async fn install(world: &World, id: &str, runtime: PluginRuntime) {
    let more = format!("runtime = \"{}\"", runtime.as_str());
    let folder = world.package(id, "1.0.0", "clock", &more);
    if runtime == Node {
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    world.kernel.install(folder, false, Patience::User).await.unwrap();
}

fn snapshot(world: &World, id: &str) -> SwitchSnapshot {
    world.kernel.plugins_with_switches().into_iter()
        .find(|(_, snapshot)| snapshot.id() == id).unwrap().1
}

fn counts(world: &World) -> (usize, usize, usize) {
    let running = lock(&world.news).iter().filter(|news| {
        matches!(news, News::Status { plugin, status: Status::Running } if &**plugin == ID)
    }).count();
    (world.fakes.launches.load(SeqCst), world.heard(ID, "\"start\""), running)
}

fn mark(world: &World) -> Vec<u8> {
    let path = world.inside("roster.json");
    let mut bytes = fs::read(&path).unwrap();
    bytes.push(b'\n');
    fs::write(path, &bytes).unwrap();
    bytes
}

async fn fail(world: &World, id: &str) {
    world.fakes.end(id, &crash().unwrap_err());
    world.until(|w| matches!(w.kernel.status(id), Some(Status::Off { why: Some(Why::Faults { .. }) }))).await;
}

async fn broken(world: &World, reason: &str) {
    world.until(|w| matches!(w.kernel.status(ID), Some(Status::Broken { why }) if why == reason)).await;
}

async fn retry(world: &World, old: &SwitchSnapshot) -> Result<SwitchOutcome, SwitchError> {
    world.kernel.apply_plugin_switch(old, Retry).await
}

fn requested(written: bool) -> Result<SwitchOutcome, SwitchError> {
    Ok(Enabled { written, start: Requested })
}

#[tokio::test]
async fn two_windows_and_a_double_click_cannot_retry_a_second_identical_fault_after_running() {
    for runtime in [Rust, Node] {
        let world = scene(true);
        install(&world, ID, runtime).await;
        world.up(ID).await;
        fail(&world, ID).await;
        let first = snapshot(&world, ID);
        let other = snapshot(&world, ID);
        assert!(first.can_retry());
        assert_eq!(first, other);
        let saved = mark(&world);
        assert_eq!(retry(&world, &other).await, requested(true));
        world.up(ID).await;
        assert_ne!(fs::read(world.inside("roster.json")).unwrap(), saved);
        assert_eq!(counts(&world), (2, 2, 2));
        fail(&world, ID).await;
        let fresh = snapshot(&world, ID);
        assert!(first.same_installation(&fresh));
        assert_ne!(first, fresh);
        let saved = mark(&world);
        assert_eq!(retry(&world, &first).await, Err(Conflict));
        assert_eq!(retry(&world, &other).await, Err(Conflict));
        assert_eq!(counts(&world), (2, 2, 2));
        assert_eq!(fs::read(world.inside("roster.json")).unwrap(), saved);
        assert_eq!(retry(&world, &fresh).await, requested(true));
        world.up(ID).await;
        assert_eq!(counts(&world), (3, 3, 3));
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn the_same_fault_during_author_start_is_a_new_incident_even_without_running() {
    for runtime in [Rust, Node] {
        let world = scene(true);
        world.fakes.script("clock", || plain(&[], |message, _| {
            if matches!(message, fuyu_api::Inbound::Start(_)) { crash() } else { Ok(()) }
        }));
        install(&world, ID, runtime).await;
        let stopped = |w: &World| matches!(w.kernel.status(ID), Some(Status::Off { why: Some(Why::Faults { .. }) }));
        world.until(stopped).await;
        let old = snapshot(&world, ID);
        assert_eq!(retry(&world, &old).await, requested(true));
        world.until(|w| w.heard(ID, "\"start\"") == 2 && stopped(w)).await;
        assert_eq!(counts(&world), (2, 2, 0));
        let saved = mark(&world);
        assert_eq!(retry(&world, &old).await, Err(Conflict));
        assert_eq!(fs::read(world.inside("roster.json")).unwrap(), saved);
        world.fakes.script("clock", quiet);
        assert_eq!(retry(&world, &snapshot(&world, ID)).await, requested(true));
        world.up(ID).await;
        assert_eq!(counts(&world), (3, 3, 1));
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn queued_retry_checks_the_original_incident_after_the_first_launch_is_refused() {
    for reason in ["suspended", Status::NODE_UNAVAILABLE] {
        let world = scene(true);
        lock(&world.fakes.refuse).push(Refusal::Suspended("suspended".into()));
        install(&world, ID, Node).await;
        broken(&world, "suspended").await;
        let first = snapshot(&world, ID);
        let other = snapshot(&world, ID);
        assert!(first.runtime_blocked() && first.suspended());
        assert_eq!(first, other);
        let refusal = if reason == Status::NODE_UNAVAILABLE {
            Refusal::MissingRuntime
        } else {
            Refusal::Suspended(reason.into())
        };
        lock(&world.fakes.refuse).push(refusal);
        let saved = mark(&world);
        let gate = lock(&world.kernel.0.book).units[ID].gate.clone();
        let held = gate.lock_owned().await;
        let enqueue = |snapshot: SwitchSnapshot| {
            let kernel = world.kernel.clone();
            tokio::spawn(async move { kernel.apply_plugin_switch(&snapshot, Retry).await })
        };
        timeout(WAIT, async {
            let winner = enqueue(other);
            while world.kernel.0.changes.try_write().is_ok() {
                tokio::task::yield_now().await;
            }
            let mut barrier = std::pin::pin!(gate.lock_owned());
            std::future::poll_fn(|cx| {
                assert!(barrier.as_mut().poll(cx).is_pending());
                std::task::Poll::Ready(())
            }).await;
            let waiting = Arc::strong_count(&gate.serial);
            let late = enqueue(first.clone());
            while Arc::strong_count(&gate.serial) == waiting {
                tokio::task::yield_now().await;
            }
            drop(held);
            let between = barrier.await;
            assert_eq!(winner.await.unwrap(), requested(false));
            world.until(|w| w.fakes.launches.load(SeqCst) == 2).await;
            broken(&world, reason).await;
            assert_eq!(counts(&world), (2, 0, 0));
            drop(between);
            assert_eq!(late.await.unwrap(), Err(Conflict));
        }).await.unwrap();
        let fresh = snapshot(&world, ID);
        assert!(first.same_installation(&fresh));
        assert_eq!(fresh.suspended(), reason != Status::NODE_UNAVAILABLE);
        assert_ne!(first, fresh);
        assert_eq!(counts(&world), (2, 0, 0));
        assert_eq!(retry(&world, &fresh).await, requested(false));
        world.up(ID).await;
        assert!(!snapshot(&world, ID).suspended());
        assert_eq!(counts(&world), (3, 1, 1));
        assert_eq!(fs::read(world.inside("roster.json")).unwrap(), saved);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn blocked_probes_do_not_consume_a_retry_but_disable_and_reenable_do() {
    let world = scene(false);
    install(&world, ID, Node).await;
    let old = snapshot(&world, ID);
    let saved = mark(&world);
    assert_eq!(retry(&world, &old).await, Ok(Enabled { written: false, start: RuntimeBlocked }));
    assert_eq!(snapshot(&world, ID), old);
    assert_eq!(fs::read(world.inside("roster.json")).unwrap(), saved);
    assert_eq!(world.kernel.apply_plugin_switch(&old, Disable).await, Ok(Disabled));
    assert_eq!(retry(&world, &old).await, Err(Conflict));
    let disabled = snapshot(&world, ID);
    assert_eq!(world.kernel.apply_plugin_switch(&disabled, Enable).await,
        Ok(Enabled { written: true, start: RuntimeBlocked }));
    world.fakes.node.store(true, SeqCst);
    assert_eq!(retry(&world, &old).await, Err(Conflict));
    assert_eq!(counts(&world), (0, 0, 0));
    let current = snapshot(&world, ID);
    lock(&world.fakes.refuse).push(Refusal::MissingRuntime);
    assert_eq!(retry(&world, &current).await, requested(false));
    world.until(|w| w.fakes.launches.load(SeqCst) == 1).await;
    broken(&world, Status::NODE_UNAVAILABLE).await;
    assert_eq!(retry(&world, &current).await, Err(Conflict));
    assert_eq!(counts(&world), (1, 0, 0));
    assert_eq!(retry(&world, &snapshot(&world, ID)).await, requested(false));
    world.up(ID).await;
    assert_eq!(counts(&world), (2, 1, 1));
    world.kernel.close().await;
}

#[tokio::test]
async fn node_disappears_again_after_a_real_running_transition() {
    let world = scene(false);
    install(&world, ID, Node).await;
    let old = snapshot(&world, ID);
    let saved = mark(&world);
    world.fakes.node.store(true, SeqCst);
    assert_eq!(retry(&world, &snapshot(&world, ID)).await, requested(false));
    world.up(ID).await;
    world.fakes.node.store(false, SeqCst);
    world.fakes.end(ID, &crate::Ending::ProcessLost { running: true, alone: false });
    broken(&world, Status::NODE_UNAVAILABLE).await;
    let fresh = snapshot(&world, ID);
    assert!(fresh.runtime_blocked() && fresh.same_installation(&old));
    assert_ne!(fresh, old);
    world.fakes.node.store(true, SeqCst);
    assert_eq!(retry(&world, &old).await, Err(Conflict));
    assert_eq!(counts(&world), (1, 1, 1));
    assert_eq!(retry(&world, &fresh).await, requested(false));
    world.up(ID).await;
    assert_eq!(counts(&world), (2, 2, 2));
    assert_eq!(fs::read(world.inside("roster.json")).unwrap(), saved);
    world.kernel.close().await;
}

#[tokio::test]
async fn failed_roster_write_and_another_plugins_retry_leave_the_first_incident_intact() {
    let world = scene(true);
    for (id, runtime) in [(ID, Rust), (OTHER, Node)] {
        install(&world, id, runtime).await;
        world.up(id).await;
        fail(&world, id).await;
    }
    let first = snapshot(&world, ID);
    let path = world.inside("roster.json");
    let bytes = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(retry(&world, &first).await, Err(SaveFailed));
    fs::remove_dir(&path).unwrap();
    fs::write(path, bytes).unwrap();
    assert_eq!(snapshot(&world, ID), first);
    let gate = lock(&world.kernel.0.book).units[ID].gate.clone();
    let held = gate.lock_owned().await;
    let other = async {
        while world.kernel.0.changes.try_write().is_ok() {
            tokio::task::yield_now().await;
        }
        assert_eq!(retry(&world, &snapshot(&world, OTHER)).await, requested(true));
        world.up(OTHER).await;
        assert_eq!(snapshot(&world, ID), first);
        drop(held);
    };
    let (result, ()) = timeout(WAIT, async { tokio::join!(retry(&world, &first), other) }).await.unwrap();
    assert_eq!(result, requested(true));
    world.up(ID).await;
    assert_eq!(counts(&world), (4, 2, 2));
    world.kernel.close().await;
}

#[tokio::test]
async fn one_start_message_consumes_both_views_before_the_unit_handles_it() {
    let world = scene(false);
    install(&world, ID, Node).await;
    let (tx, mut rx) = mpsc::unbounded_channel();
    let original = {
        let mut book = lock(&world.kernel.0.book);
        std::mem::replace(&mut book.units.get_mut(ID).unwrap().tx, tx)
    };
    let first = snapshot(&world, ID);
    let second = snapshot(&world, ID);
    let saved = mark(&world);
    world.fakes.node.store(true, SeqCst);
    let release = async {
        let Some(Msg::Released(done)) = rx.recv().await else { panic!() };
        done.send(Ok(())).unwrap();
    };
    let (result, ()) = timeout(WAIT, async { tokio::join!(retry(&world, &first), release) }).await.unwrap();
    assert_eq!(result, requested(false));
    assert_eq!(retry(&world, &first).await, Err(Conflict));
    assert_eq!(retry(&world, &second).await, Err(Conflict));
    assert!(matches!(rx.try_recv(), Ok(Msg::On { start: true, .. })));
    assert!(rx.try_recv().is_err());
    assert_eq!(counts(&world), (0, 0, 0));
    assert_eq!(fs::read(world.inside("roster.json")).unwrap(), saved);
    lock(&world.kernel.0.book).units.get_mut(ID).unwrap().tx = original;
    world.kernel.close().await;
}

#[tokio::test]
async fn a_failed_release_does_not_authorize_a_second_attempt_or_prevent_a_fresh_one() {
    let world = scene(true);
    let blocked = Arc::new(AtomicBool::new(true));
    let check = blocked.clone();
    world.kernel.system_with_result("timer", move |_| {
        if check.load(SeqCst) { Err("cleanup".into()) } else { Ok(()) }
    }, |_| Ok(())).unwrap();
    install(&world, ID, Rust).await;
    world.up(ID).await;
    world.fakes.end(ID, &crash().unwrap_err());
    world.until(|w| matches!(w.kernel.status(ID), Some(Status::Broken { .. }))).await;
    let old = snapshot(&world, ID);
    let saved = mark(&world);
    assert_eq!(retry(&world, &old).await, Err(SwitchError::ReleaseFailed));
    assert_eq!(retry(&world, &old).await, Err(Conflict));
    assert_eq!(counts(&world), (1, 1, 1));
    assert_eq!(fs::read(world.inside("roster.json")).unwrap(), saved);
    blocked.store(false, SeqCst);
    assert_eq!(retry(&world, &snapshot(&world, ID)).await, requested(true));
    world.up(ID).await;
    assert_eq!(counts(&world), (2, 2, 2));
    world.kernel.close().await;
}

#[tokio::test]
async fn empty_suspended_refusal_falls_back_to_paused_message() {
    let world = scene(true);
    lock(&world.fakes.refuse).push(Refusal::Suspended("   ".into()));
    install(&world, ID, Node).await;
    world.until(|w| matches!(w.kernel.status(ID), Some(Status::Broken { .. }))).await;
    let Some(Status::Broken { why }) = world.kernel.status(ID) else { panic!() };
    assert!(why.contains("暂停") && why.contains("Paused"), "{why}");
    assert_ne!(why, Status::NODE_UNAVAILABLE);
    let paused = snapshot(&world, ID);
    assert!(paused.runtime_blocked() && paused.suspended());
    assert_eq!(world.kernel.apply_plugin_switch(&paused, Disable).await, Ok(Disabled));
    assert!(!snapshot(&world, ID).suspended());
    world.kernel.close().await;
}
