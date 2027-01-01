use std::{
    pin::pin,
    sync::{Mutex, atomic::Ordering::SeqCst, mpsc},
    time::Duration,
};

use app_kernel::{News, Patience, Refusal, Status, SwitchReason, SwitchSnapshot, Why};
use futures::poll;

use super::{Arc, AtomicBool, AtomicUsize, Failure, Market, Stuck, Which, World, fake, fs, setup};

mod ownership;

const FIRST: &str = "@a/clock";
const SECOND: &str = "@b/clock";

async fn install_node(world: &World, id: &str, version: &str, more: &str) {
    let folder = world.package(id, version, "quiet", &format!("runtime = \"node\"\n{more}"));
    fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    world.kernel.install(folder, false, Patience::User).await.unwrap();
}

async fn scene(ids: &[&str]) -> (World, Arc<Market>, Arc<AtomicUsize>) {
    let world = World::new();
    world.fakes.script("quiet", fake::quiet);
    world.kernel.start(Which::All).await;
    for id in ids {
        install_node(&world, id, "1.0.0", "").await;
        assert!(snapshot(&world, id).runtime_blocked());
        assert_eq!(world.kernel.status(id), Some(Status::Broken { why: Status::NODE_UNAVAILABLE.into() }));
    }
    let told = Arc::new(AtomicUsize::new(0));
    let market = Market::open(setup(&world, Arc::clone(&told))).unwrap();
    (world, market, told)
}

fn snapshot(world: &World, id: &str) -> SwitchSnapshot {
    world.kernel.plugins_with_switches().into_iter()
        .find(|(_, switch)| switch.id() == id).unwrap().1
}

fn reports(world: &World) -> usize {
    fake::lock(&world.news).iter().filter(|news| matches!(news, News::Plugins)).count()
}

fn record(market: &Market, id: &str, why: Failure) -> Stuck {
    let stuck = market.node_error(id, &why);
    market.report(id, &stuck);
    stuck
}

fn kept(market: &Market, id: &str, why: &Failure, stuck: &Stuck) {
    let now = market.now();
    let failure = now.node_failures.get(id).unwrap();
    assert_eq!(&failure.why, why);
    assert_eq!(now.stuck.get(id), Some(stuck));
    assert!(!failure.retrying() && !now.retrying.contains(id));
}

#[tokio::test]
async fn disabling_the_second_clock_during_the_first_request_keeps_its_choice_and_failure() {
    let (world, market, told) = scene(&[FIRST, SECOND]).await;
    let original = snapshot(&world, FIRST);
    record(&market, FIRST, Failure::DiskFull);
    let other = record(&market, SECOND, Failure::Missing);
    world.fakes.node.store(true, SeqCst);
    let mut wake = pin!(market.wake_node_plugins());
    assert!(poll!(wake.as_mut()).is_pending());
    world.up(FIRST).await;
    world.kernel.turn_off(SECOND, Why::User).await.unwrap();
    wake.await;

    let current = snapshot(&world, FIRST);
    assert!(original.same_installation(&current) && current.saved_on() && !current.runtime_blocked());
    assert_eq!(snapshot(&world, SECOND).off(), Some(SwitchReason::User));
    assert!(!market.now().node_failures.contains_key(FIRST));
    assert!(!market.now().stuck.contains_key(FIRST));
    kept(&market, SECOND, &Failure::Missing, &other);
    assert_eq!(told.load(SeqCst), 1);
    market.wake_node_plugins().await;
    assert_eq!(world.fakes.launches.load(SeqCst), 1);
    assert_eq!(told.load(SeqCst), 1);
    world.kernel.close().await;
}

#[tokio::test]
async fn switching_to_rust_removing_or_replacing_a_waiting_install_never_retargets_the_request() {
    for change in ["rust", "uninstall", "replace", "reinstall", "update"] {
        let (world, market, told) = scene(&[FIRST, SECOND]).await;
        let original = snapshot(&world, SECOND);
        let old = record(&market, SECOND, Failure::Archive);
        world.fakes.node.store(true, SeqCst);
        let mut wake = pin!(market.wake_node_plugins());
        assert!(poll!(wake.as_mut()).is_pending());
        world.up(FIRST).await;
        world.fakes.node.store(false, SeqCst);
        if matches!(change, "uninstall" | "reinstall") {
            world.kernel.uninstall(SECOND, true).await.unwrap();
        }
        match change {
            "rust" => {
                let rust = world.package(SECOND, "2.0.0", "quiet", "");
                world.kernel.install_off(rust, false, Patience::User).await.unwrap();
                assert_eq!(snapshot(&world, SECOND).off(), Some(SwitchReason::User));
            }
            "replace" | "reinstall" => install_node(&world, SECOND, "1.0.0", "").await,
            "update" => install_node(&world, SECOND, "2.0.0", "").await,
            "uninstall" => assert!(world.kernel.status(SECOND).is_none()),
            _ => unreachable!(),
        }
        if change != "uninstall" {
            assert!(!original.same_installation(&snapshot(&world, SECOND)));
        }
        let before = world.kernel.status(SECOND);
        let updates = reports(&world);
        world.fakes.node.store(true, SeqCst);
        wake.await;
        assert_eq!(world.kernel.status(SECOND), before, "{change}");
        assert_eq!(reports(&world), updates, "{change}");
        assert_eq!(world.fakes.launches.load(SeqCst), 1);
        kept(&market, SECOND, &Failure::Archive, &old);
        assert_eq!(told.load(SeqCst), 0);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn an_accepted_request_cannot_clear_the_next_installations_identical_message() {
    let (world, market, told) = scene(&[FIRST]).await;
    let original = snapshot(&world, FIRST);
    record(&market, FIRST, Failure::Missing);
    world.fakes.node.store(true, SeqCst);
    let mut wake = pin!(market.wake_node_plugins());
    assert!(poll!(wake.as_mut()).is_pending());
    world.up(FIRST).await;
    world.kernel.uninstall(FIRST, true).await.unwrap();
    install_node(&world, FIRST, "1.0.0", "").await;
    world.up(FIRST).await;
    assert!(!original.same_installation(&snapshot(&world, FIRST)));
    let later = record(&market, FIRST, Failure::Missing);
    wake.await;
    kept(&market, FIRST, &Failure::Missing, &later);
    assert_eq!(told.load(SeqCst), 0);
    world.kernel.close().await;
}

#[tokio::test]
async fn a_new_market_attempt_owns_its_error_even_if_the_failure_is_identical() {
    for failure in [Failure::DiskFull, Failure::Network("offline".into())] {
        let (world, market, told) = scene(&[FIRST]).await;
        record(&market, FIRST, Failure::DiskFull);
        world.fakes.node.store(true, SeqCst);
        let mut wake = pin!(market.wake_node_plugins());
        assert!(poll!(wake.as_mut()).is_pending());
        world.up(FIRST).await;
        let busy = market.busy(FIRST).unwrap();
        let later = record(&market, FIRST, failure.clone());
        drop(busy);
        let before = told.load(SeqCst);
        wake.await;
        kept(&market, FIRST, &failure, &later);
        assert_eq!(told.load(SeqCst), before);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn missing_again_or_busy_does_not_consume_the_failure_or_schedule_another_attempt() {
    let (world, market, told) = scene(&[FIRST]).await;
    let previous = record(&market, FIRST, Failure::Program);
    let before = reports(&world);
    market.wake_node_plugins().await;
    assert_eq!(reports(&world), before + 1);
    assert!(snapshot(&world, FIRST).runtime_blocked());
    kept(&market, FIRST, &Failure::Program, &previous);

    world.fakes.node.store(true, SeqCst);
    let backup = world.kernel.prepare_backup().await.unwrap().unwrap();
    market.wake_node_plugins().await;
    drop(backup);
    assert_eq!(reports(&world), before + 1);
    assert_eq!(world.fakes.launches.load(SeqCst), 0);
    kept(&market, FIRST, &Failure::Program, &previous);
    assert_eq!(told.load(SeqCst), 0);
    world.kernel.close().await;
}

#[tokio::test]
async fn both_a_requested_start_and_an_unmet_start_condition_retire_only_their_node_notices() {
    let (world, market, told) = scene(&[FIRST]).await;
    install_node(&world, SECOND, "1.0.0", r#"
start_if = "setting:place"
settings = [{ key = "place", kind = "folder", title = { zh = "目录", en = "Folder" }, default = "" }]
"#).await;
    record(&market, FIRST, Failure::Network("offline".into()));
    record(&market, SECOND, Failure::DiskFull);
    let outside = record(&market, "@c/clock", Failure::Missing);
    world.fakes.node.store(true, SeqCst);
    market.wake_node_plugins().await;
    world.up(FIRST).await;
    assert_eq!(world.kernel.status(SECOND), Some(Status::NotNeeded));
    assert_eq!(world.fakes.launches.load(SeqCst), 1);
    for id in [FIRST, SECOND] {
        assert!(!snapshot(&world, id).runtime_blocked());
        assert!(!market.now().stuck.contains_key(id));
        assert!(!market.now().node_failures.contains_key(id));
    }
    kept(&market, "@c/clock", &Failure::Missing, &outside);
    assert_eq!(told.load(SeqCst), 1);
    world.kernel.close().await;
}

#[tokio::test]
async fn an_unrelated_install_error_is_not_a_node_notice() {
    let (world, market, told) = scene(&[FIRST, SECOND]).await;
    let disk = Stuck::Disk("install".into());
    market.report(FIRST, &disk);
    record(&market, SECOND, Failure::Program);
    world.fakes.node.store(true, SeqCst);
    let mut wake = pin!(market.wake_node_plugins());
    assert!(poll!(wake.as_mut()).is_pending());
    market.report(SECOND, &disk);
    wake.await;
    world.up(FIRST).await;
    world.up(SECOND).await;
    assert_eq!(market.now().stuck.get(FIRST), Some(&disk));
    kept(&market, SECOND, &Failure::Program, &disk);
    assert_eq!(told.load(SeqCst), 0);
    world.kernel.close().await;
}

#[tokio::test]
async fn a_missing_runtime_marker_does_not_authorize_a_suspended_node_or_a_rust_plugin() {
    let (world, market, told) = scene(&[]).await;
    world.fakes.node.store(true, SeqCst);
    let suspended = Status::Broken { why: "suspended".into() };
    fake::lock(&world.fakes.refuse).push(Refusal::Suspended("suspended".into()));
    install_node(&world, FIRST, "1.0.0", "").await;
    world.until(|world| world.kernel.status(FIRST).as_ref() == Some(&suspended)).await;
    fake::lock(&world.fakes.refuse).push(Refusal::MissingRuntime);
    world.install(SECOND, "quiet", "").await;
    let missing = Status::Broken { why: Status::NODE_UNAVAILABLE.into() };
    world.until(|world| world.kernel.status(SECOND).as_ref() == Some(&missing)).await;
    for id in [FIRST, SECOND] {
        assert!(snapshot(&world, id).runtime_blocked());
        assert!(snapshot(&world, id).can_retry());
    }
    let before = reports(&world);
    market.wake_node_plugins().await;
    assert_eq!(reports(&world), before);
    assert_eq!(world.fakes.launches.load(SeqCst), 2);
    assert_eq!(told.load(SeqCst), 0);
    world.kernel.close().await;
}

#[tokio::test]
async fn a_requested_launch_can_lose_node_again_before_the_result_is_handled() {
    let (world, market, told) = scene(&[FIRST]).await;
    let previous = record(&market, FIRST, Failure::Missing);
    world.fakes.node.store(true, SeqCst);
    fake::lock(&world.fakes.refuse).push(Refusal::MissingRuntime);
    let mut wake = pin!(market.wake_node_plugins());
    assert!(poll!(wake.as_mut()).is_pending());
    world.until(|world| {
        world.fakes.launches.load(SeqCst) == 1
            && matches!(world.kernel.status(FIRST), Some(Status::Broken { why }) if why == Status::NODE_UNAVAILABLE)
    }).await;
    wake.await;
    assert!(snapshot(&world, FIRST).runtime_blocked());
    kept(&market, FIRST, &Failure::Missing, &previous);
    assert_eq!(world.fakes.launches.load(SeqCst), 1);
    assert_eq!(told.load(SeqCst), 0);
    world.kernel.close().await;
}

#[tokio::test]
async fn cleanup_failure_stops_recovery_without_a_second_launch() {
    let (world, market, told) = scene(&[]).await;
    let fail = Arc::new(AtomicBool::new(true));
    let blocked = Arc::clone(&fail);
    world.kernel.system_with_result("timer", move |_| {
        if blocked.load(SeqCst) { Err("busy".into()) } else { Ok(()) }
    }, |_| Ok(())).unwrap();
    world.fakes.node.store(true, SeqCst);
    fake::lock(&world.fakes.refuse).push(Refusal::MissingRuntime);
    install_node(&world, FIRST, "1.0.0", "").await;
    world.until(|world| {
        matches!(world.kernel.status(FIRST), Some(Status::Broken { why }) if why == Status::NODE_UNAVAILABLE)
    }).await;
    let previous = record(&market, FIRST, Failure::ArchiveHash);
    let before = reports(&world);
    market.wake_node_plugins().await;
    assert!(matches!(world.kernel.status(FIRST), Some(Status::Broken { why }) if why != Status::NODE_UNAVAILABLE));
    assert_eq!(reports(&world), before);
    assert_eq!(world.fakes.launches.load(SeqCst), 1);
    kept(&market, FIRST, &Failure::ArchiveHash, &previous);
    assert_eq!(told.load(SeqCst), 0);
    fail.store(false, SeqCst);
    world.kernel.close().await;
}

#[tokio::test]
async fn saved_stop_reasons_and_a_hunt_survive_while_another_clock_recovers() {
    for why in [
        Some(Why::Paused),
        Some(Why::Faults { detail: "fault".into() }),
        Some(Why::Revoked { detail: "revoked".into() }),
        None,
    ] {
        let (world, market, told) = scene(&[FIRST, SECOND]).await;
        let previous = record(&market, SECOND, Failure::Missing);
        world.fakes.node.store(true, SeqCst);
        let mut wake = pin!(market.wake_node_plugins());
        assert!(poll!(wake.as_mut()).is_pending());
        world.up(FIRST).await;
        if let Some(why) = why {
            world.kernel.turn_off(SECOND, why).await.unwrap();
        } else {
            world.kernel.begin_hunt().await.unwrap();
            let paused = snapshot(&world, SECOND);
            assert!(paused.saved_on() && paused.hunted() && paused.paused());
        }
        let stopped = snapshot(&world, SECOND);
        let before = reports(&world);
        wake.await;
        market.wake_node_plugins().await;
        assert_eq!(snapshot(&world, SECOND), stopped);
        assert_eq!(reports(&world), before);
        kept(&market, SECOND, &Failure::Missing, &previous);
        assert_eq!(world.fakes.launches.load(SeqCst), 1);
        assert_eq!(told.load(SeqCst), 0);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn an_intervening_market_withdrawal_blocks_only_the_matching_publisher() {
    let (world, market, told) = scene(&[FIRST, SECOND]).await;
    let previous = record(&market, SECOND, Failure::Program);
    world.fakes.node.store(true, SeqCst);
    let mut wake = pin!(market.wake_node_plugins());
    assert!(poll!(wake.as_mut()).is_pending());
    world.up(FIRST).await;
    market.now().revoked = Arc::new(serde_json::from_value(serde_json::json!({
        "entries": { "one": {
            "id": "one", "name": SECOND, "version": "1.0.0", "level": "disable",
            "reason": { "zh": "已撤下", "en": "Withdrawn" }
        } }
    })).unwrap());
    let before = reports(&world);
    wake.await;
    assert_eq!(reports(&world), before);
    assert!(snapshot(&world, SECOND).runtime_blocked());
    kept(&market, SECOND, &Failure::Program, &previous);
    assert_eq!(world.fakes.launches.load(SeqCst), 1);
    assert_eq!(told.load(SeqCst), 0);
    world.kernel.close().await;
}

#[tokio::test]
async fn overlapping_notifications_request_each_eligible_start_once_and_remove_both_notices_together() {
    let (world, market, told) = scene(&[FIRST, SECOND]).await;
    record(&market, FIRST, Failure::Missing);
    record(&market, SECOND, Failure::DiskFull);
    let before = reports(&world);
    world.fakes.node.store(true, SeqCst);
    let mut first = pin!(market.wake_node_plugins());
    assert!(poll!(first.as_mut()).is_pending());
    market.wake_node_plugins().await;
    first.await;
    world.up(FIRST).await;
    world.up(SECOND).await;
    assert_eq!(reports(&world), before + 2);
    assert_eq!(world.fakes.launches.load(SeqCst), 2);
    assert!(market.now().stuck.is_empty());
    assert!(market.now().node_failures.is_empty());
    assert!(market.now().retrying.is_empty());
    assert_eq!(told.load(SeqCst), 1);
    world.kernel.close().await;
}

#[tokio::test]
async fn a_saved_fault_during_cleanup_overrides_a_still_visible_missing_node_status() {
    let (world, market, told) = scene(&[FIRST]).await;
    let previous = record(&market, FIRST, Failure::Missing);
    let (entered, waiting) = tokio::sync::oneshot::channel();
    let (resume, paused) = mpsc::channel();
    let release = Mutex::new(Some((entered, paused)));
    world.kernel.system("timer", move |_| {
        if let Some((entered, paused)) = fake::lock(&release).take() {
            let _ = entered.send(());
            let _ = paused.recv_timeout(Duration::from_secs(5));
        }
    }, |_| Ok(())).unwrap();
    let stopping = world.kernel.turn_off(FIRST, Why::Faults { detail: "fault".into() });
    let recover = async {
        tokio::time::timeout(Duration::from_secs(5), waiting).await.unwrap().unwrap();
        let during = snapshot(&world, FIRST);
        assert!(during.runtime_blocked() && during.can_retry() && !during.saved_on());
        assert_eq!(world.kernel.status(FIRST), Some(Status::Broken { why: Status::NODE_UNAVAILABLE.into() }));
        world.fakes.node.store(true, SeqCst);
        let mut wake = pin!(market.wake_node_plugins());
        let pending = poll!(wake.as_mut()).is_pending();
        resume.send(()).unwrap();
        if pending {
            wake.await;
        }
    };
    let (stopped, ()) = tokio::join!(stopping, recover);
    stopped.unwrap();
    assert_eq!(snapshot(&world, FIRST).off(), Some(SwitchReason::Faults));
    assert_eq!(world.fakes.launches.load(SeqCst), 0);
    kept(&market, FIRST, &Failure::Missing, &previous);
    assert_eq!(told.load(SeqCst), 0);
    world.kernel.close().await;
}

#[tokio::test]
async fn a_repack_holding_the_kernel_gate_invalidates_the_waiting_retry() {
    let (world, market, told) = scene(&[FIRST]).await;
    let original = snapshot(&world, FIRST);
    let previous = record(&market, FIRST, Failure::DiskFull);
    let (arrived, waiting) = tokio::sync::oneshot::channel();
    let (resume, paused) = tokio::sync::oneshot::channel();
    *fake::lock(&world.fakes.stopping) = Some(Box::pin(async move {
        let _ = arrived.send(());
        let _ = paused.await;
    }));
    let mut update = pin!(install_node(&world, FIRST, "1.0.0", ""));
    tokio::select! {
        () = &mut update => panic!("换包没有等到旧实例释放"),
        ready = tokio::time::timeout(Duration::from_secs(5), waiting) => ready.unwrap().unwrap(),
    }
    assert_eq!(snapshot(&world, FIRST), original);
    let mut wake = pin!(market.wake_node_plugins());
    assert!(poll!(wake.as_mut()).is_pending());
    resume.send(()).unwrap();
    update.await;
    world.fakes.node.store(true, SeqCst);
    wake.await;
    let current = snapshot(&world, FIRST);
    assert!(!original.same_installation(&current));
    assert!(current.saved_on() && current.runtime_blocked());
    kept(&market, FIRST, &Failure::DiskFull, &previous);
    assert_eq!(told.load(SeqCst), 0);
    assert_eq!(world.fakes.launches.load(SeqCst), 0);
    world.kernel.close().await;
}

#[tokio::test]
async fn only_the_enabled_clock_is_requested_and_a_new_node_install_cannot_join_the_batch() {
    let (world, market, told) = scene(&[FIRST, SECOND]).await;
    world.kernel.turn_off(FIRST, Why::User).await.unwrap();
    let other = "@c/clock";
    let rust = world.package(other, "1.0.0", "quiet", "");
    world.kernel.install_off(rust, false, Patience::User).await.unwrap();
    world.fakes.node.store(true, SeqCst);
    let mut wake = pin!(market.wake_node_plugins());
    assert!(poll!(wake.as_mut()).is_pending());
    world.up(SECOND).await;
    world.kernel.uninstall(other, true).await.unwrap();
    world.fakes.node.store(false, SeqCst);
    install_node(&world, other, "2.0.0", "").await;
    let later = record(&market, other, Failure::Missing);
    world.fakes.node.store(true, SeqCst);
    wake.await;
    assert_eq!(snapshot(&world, FIRST).off(), Some(SwitchReason::User));
    assert!(snapshot(&world, other).runtime_blocked());
    kept(&market, other, &Failure::Missing, &later);
    assert_eq!(world.fakes.launches.load(SeqCst), 1);
    assert_eq!(told.load(SeqCst), 0);
    world.kernel.close().await;
}
