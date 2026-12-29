mod receipt;

use std::{
    fs,
    sync::{Arc, atomic::{AtomicBool, Ordering::SeqCst}},
};

use fuyu_api::PluginRuntime::{self, Node, Rust};

use crate::{
    News, Patience, Status, SwitchAction, SwitchError, SwitchOutcome, SwitchReason, SwitchSnapshot, SwitchStart,
    Verdict, Which, Why,
    fake::{World, quiet},
    lock,
};

const ID: &str = "@sample/clock";
const OTHER: &str = "@second/clock";
const FAILED: &str = "clock release failed";

fn snapshot(world: &World, id: &str) -> SwitchSnapshot {
    world.kernel.plugins_with_switches().into_iter()
        .find_map(|(_, switch)| (switch.id() == id).then_some(switch))
        .unwrap()
}

fn starts_and_ready(world: &World, id: &str, count: usize) {
    assert_eq!(world.heard(id, "\"start\""), count);
    let ready = lock(&world.news).iter().filter(|news| {
        matches!(news, News::Status { plugin, status: Status::Running } if &**plugin == id)
    }).count();
    assert_eq!(ready, count);
}

fn paused() -> Status {
    Status::Off { why: Some(Why::Paused) }
}

fn pending(world: &World, hunted: bool) {
    let switch = snapshot(world, ID);
    assert!(switch.saved_on() && switch.paused() && !switch.can_retry());
    assert_eq!(switch.hunted(), hunted);
    assert!(matches!(world.kernel.status(ID), Some(Status::Broken { why }) if why.contains(FAILED)));
    assert_eq!(world.fakes.running(ID), 0);
    starts_and_ready(world, ID, 1);
}

async fn running(runtime: PluginRuntime) -> World {
    let world = World::new();
    world.fakes.node.store(true, SeqCst);
    world.fakes.script("quiet", quiet);
    let extra = format!("runtime = \"{}\"", runtime.as_str());
    let folder = world.package(ID, "1.0.0", "quiet", &extra);
    if runtime == Node {
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(ID).await;
    world
}

async fn interrupted(runtime: PluginRuntime, both: bool) -> (World, Arc<AtomicBool>) {
    let world = running(runtime).await;
    if both {
        world.install(OTHER, "quiet", "").await;
        world.up(OTHER).await;
    }
    let blocked = Arc::new(AtomicBool::new(true));
    let fail = Arc::clone(&blocked);
    world.kernel.system_with_result("timer", move |plugin| {
        if plugin == ID && fail.load(SeqCst) { Err(FAILED.into()) } else { Ok(()) }
    }, |_| Ok(())).unwrap();
    assert!(world.kernel.begin_hunt().await.unwrap_err().contains(FAILED));
    let hunt = world.kernel.hunt().unwrap();
    assert_eq!(hunt.paused, hunt.suspects);
    assert_eq!(hunt.paused, if both { vec![ID, OTHER] } else { vec![ID] });
    assert!(world.trouble(FAILED));
    pending(&world, true);
    if both {
        assert_eq!(world.kernel.status(OTHER), Some(paused()));
        starts_and_ready(&world, OTHER, 1);
    }
    (world, blocked)
}

#[tokio::test(start_paused = true)]
async fn release_before_end_keeps_the_pause_until_the_search_finishes() {
    for runtime in [Rust, Node] {
        let (world, blocked) = interrupted(runtime, false).await;
        blocked.store(false, SeqCst);
        world.until(|w| w.kernel.status(ID) == Some(paused())).await;
        let held = snapshot(&world, ID);
        assert!(held.saved_on() && held.paused() && held.hunted());
        starts_and_ready(&world, ID, 1);
        world.kernel.end_hunt().await.unwrap();
        world.up(ID).await;
        assert!(world.kernel.hunt().is_none());
        let on = snapshot(&world, ID);
        assert!(on.same_installation(&held) && on.saved_on() && !on.paused() && !on.hunted());
        assert_eq!(world.kernel.apply_plugin_switch(&on, SwitchAction::Enable).await, Ok(SwitchOutcome::Unchanged));
        world.kernel.end_hunt().await.unwrap();
        starts_and_ready(&world, ID, 2);
        world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn end_before_release_reports_failure_and_recovers_each_publisher_once() {
    for runtime in [Rust, Node] {
        let (world, blocked) = interrupted(runtime, true).await;
        for _ in 0..2 {
            assert!(world.kernel.end_hunt().await.unwrap_err().contains(FAILED));
            assert!(world.kernel.hunt().is_none());
            pending(&world, false);
            world.up(OTHER).await;
            assert!(!snapshot(&world, OTHER).paused());
            starts_and_ready(&world, OTHER, 2);
        }
        blocked.store(false, SeqCst);
        world.up(ID).await;
        world.kernel.end_hunt().await.unwrap();
        for id in [ID, OTHER] {
            let switch = snapshot(&world, id);
            assert!(switch.saved_on() && !switch.paused() && !switch.hunted());
            starts_and_ready(&world, id, 2);
        }
        world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_persistent_failure_never_reports_a_successful_resume() {
    let (world, _blocked) = interrupted(Rust, false).await;
    assert!(world.kernel.answer_hunt(true).await.unwrap_err().contains(FAILED));
    pending(&world, false);
    assert!(world.kernel.end_hunt().await.unwrap_err().contains(FAILED));
    pending(&world, false);
    world.kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn enabling_after_a_failed_end_is_not_a_no_op_and_does_not_race_the_receipt() {
    let (world, blocked) = interrupted(Node, false).await;
    assert!(world.kernel.end_hunt().await.is_err());
    let pending = snapshot(&world, ID);
    assert_eq!(
        world.kernel.apply_plugin_switch(&pending, SwitchAction::Enable).await,
        Err(SwitchError::ReleaseFailed)
    );
    starts_and_ready(&world, ID, 1);
    blocked.store(false, SeqCst);
    assert_eq!(
        world.kernel.apply_plugin_switch(&pending, SwitchAction::Enable).await,
        Ok(SwitchOutcome::Enabled { written: false, start: SwitchStart::Requested })
    );
    world.up(ID).await;
    world.kernel.end_hunt().await.unwrap();
    starts_and_ready(&world, ID, 2);
    world.kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn an_old_release_obeys_the_next_hunt_and_its_verdict() {
    let (world, blocked) = interrupted(Node, true).await;
    assert!(world.kernel.end_hunt().await.is_err());
    world.up(OTHER).await;
    world.kernel.begin_hunt().await.unwrap();
    blocked.store(false, SeqCst);
    world.until(|w| w.kernel.status(ID) == Some(paused())).await;
    let Verdict::Again(hunt) = world.kernel.answer_hunt(false).await.unwrap() else { panic!() };
    assert_eq!(hunt.paused, [ID]);
    world.up(OTHER).await;
    starts_and_ready(&world, ID, 1);
    assert_eq!(world.kernel.answer_hunt(false).await.unwrap(), Verdict::Found(ID.into()));
    assert_eq!(snapshot(&world, ID).off(), Some(SwitchReason::Faults));
    world.kernel.end_hunt().await.unwrap();
    starts_and_ready(&world, ID, 1);
    starts_and_ready(&world, OTHER, 3);
    world.kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn saved_stops_before_or_after_end_own_the_remaining_cleanup() {
    for end_first in [false, true] {
        for why in [Why::User, Why::Faults { detail: "fault".into() }, Why::Revoked { detail: "removed".into() }] {
            let (world, blocked) = interrupted(Rust, false).await;
            if end_first {
                assert!(world.kernel.end_hunt().await.is_err());
            }
            if why == Why::User {
                let switch = snapshot(&world, ID);
                assert_eq!(world.kernel.apply_plugin_switch(&switch, SwitchAction::Disable).await,
                    Ok(SwitchOutcome::DisabledCleanupFailed));
            } else {
                assert!(world.kernel.turn_off(ID, why.clone()).await.unwrap_err().contains(FAILED));
            }
            assert!(!snapshot(&world, ID).saved_on());
            blocked.store(false, SeqCst);
            world.until(|w| w.kernel.status(ID) == Some(Status::Off { why: Some(why.clone()) })).await;
            world.kernel.end_hunt().await.unwrap();
            let off = snapshot(&world, ID);
            assert!(!off.saved_on() && !off.paused() && !off.hunted());
            starts_and_ready(&world, ID, 1);
            world.kernel.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn replacing_the_same_version_does_not_inherit_an_old_pause_release() {
    for reinstall in [false, true] {
        let (world, blocked) = interrupted(Rust, true).await;
        let old = snapshot(&world, ID);
        blocked.store(false, SeqCst);
        if reinstall {
            world.kernel.uninstall(ID, false).await.unwrap();
        }
        let folder = world.package(ID, "1.0.0", "quiet", "");
        if reinstall {
            world.kernel.install_off(folder, false, Patience::User).await.unwrap();
        } else {
            world.kernel.install(folder, false, Patience::User).await.unwrap();
        }
        let replacement = snapshot(&world, ID);
        assert!(!old.same_installation(&replacement));
        world.kernel.end_hunt().await.unwrap();
        world.kernel.end_hunt().await.unwrap();
        world.up(OTHER).await;
        starts_and_ready(&world, OTHER, 2);
        starts_and_ready(&world, ID, 1);
        let current = snapshot(&world, ID);
        if reinstall {
            assert_eq!(current.off(), Some(SwitchReason::User));
        } else {
            assert!(current.saved_on() && current.paused() && !current.hunted());
            assert_eq!(world.kernel.apply_plugin_switch(&current, SwitchAction::Enable).await,
                Ok(SwitchOutcome::Enabled { written: false, start: SwitchStart::Requested }));
            world.up(ID).await;
            starts_and_ready(&world, ID, 2);
        }
        world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_restored_search_respects_the_current_startup_mode() {
    for which in [Which::All, Which::Official, Which::OfficialBefore, Which::Nothing] {
        let (world, _blocked) = interrupted(Rust, false).await;
        let world = world.again_with(which).await;
        assert!(snapshot(&world, ID).hunted());
        assert_eq!(world.kernel.status(ID), Some(paused()));
        world.kernel.end_hunt().await.unwrap();
        if which == Which::All {
            world.up(ID).await;
        } else {
            assert!(snapshot(&world, ID).paused());
            assert_eq!(world.kernel.status(ID), Some(paused()));
            assert_eq!(world.heard(ID, "\"start\""), 1);
        }
        world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn replacing_a_paused_package_before_the_first_answer_after_restart_does_not_resume_it() {
    let world = running(Rust).await;
    world.kernel.begin_hunt().await.unwrap();
    let world = world.again().await;
    let original = snapshot(&world, ID);
    world.install(ID, "quiet", "").await;
    assert!(!original.same_installation(&snapshot(&world, ID)));
    world.kernel.end_hunt().await.unwrap();
    world.kernel.end_hunt().await.unwrap();
    assert_eq!(world.kernel.status(ID), Some(paused()));
    assert!(snapshot(&world, ID).paused());
    assert_eq!(world.heard(ID, "\"start\""), 1);
    world.kernel.close().await;
}
