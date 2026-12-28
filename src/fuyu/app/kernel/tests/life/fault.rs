use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
};

use app_kernel::{
    Ending, Fault, Patience, Status,
    SwitchAction::{Disable, Enable, Retry},
    SwitchError::{Conflict, Paused, Revoked, SaveFailed, UserDisabled},
    SwitchOutcome::{Disabled, DisabledCleanupFailed, Enabled},
    SwitchReason, SwitchSnapshot, SwitchStart, Why,
};
use fuyu_api::{
    Inbound,
    PluginRuntime::{self, Node, Rust},
};
use serde_json::Value;

use super::{
    fake::{World, crash, plain, quiet},
    off_by_faults,
};

const ID: &str = "@sample/clock";
const OTHER: &str = "@other/clock";

fn snapshot(world: &World, id: &str) -> SwitchSnapshot {
    world.kernel.plugins_with_switches().into_iter()
        .find_map(|(_, switch)| (switch.id() == id).then_some(switch))
        .unwrap()
}

fn saved(world: &World, id: &str) -> Option<Why> {
    let bytes = fs::read(world.inside("roster.json")).unwrap();
    let roster: Value = serde_json::from_slice(&bytes).unwrap();
    let entry = &roster["plugins"][id];
    assert!(entry.is_object());
    serde_json::from_value(entry["off"].clone()).unwrap()
}

fn disabled(world: &World, id: &str, why: Why, reason: SwitchReason) -> SwitchSnapshot {
    assert_eq!(saved(world, id), Some(why.clone()));
    assert_eq!(world.kernel.status(id), Some(Status::Off { why: Some(why) }));
    let switch = snapshot(world, id);
    assert_eq!(switch.off(), Some(reason));
    assert_eq!(switch.can_retry(), reason == SwitchReason::Faults);
    switch
}

async fn install(world: &World, runtime: PluginRuntime, script: &str) {
    world.fakes.node.store(true, SeqCst);
    let more = format!("runtime = \"{}\"", runtime.as_str());
    let folder = world.package(ID, "1.0.0", script, &more);
    if runtime == Node {
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    world.kernel.install(folder, false, Patience::User).await.unwrap();
}

async fn running(runtime: PluginRuntime, faults: usize) -> World {
    let world = World::new();
    world.fakes.script("clock", || plain(&[], |message, _| {
        if matches!(message, Inbound::Stop { .. }) {
            return Err(Ending::Fault { fault: Fault::Code, detail: "last fault on stop".into() });
        }
        Ok(())
    }));
    world.fakes.script("quiet", quiet);
    install(&world, runtime, "clock").await;
    world.up(ID).await;
    for prior in 1..=faults {
        world.fakes.end(ID, &crash().unwrap_err());
        world.until(|w| {
            w.heard(ID, "\"start\"") == prior + 1 && w.kernel.status(ID) == Some(Status::Running)
        }).await;
        assert_eq!(saved(&world, ID), None);
        assert!(!snapshot(&world, ID).can_retry());
    }
    world
}

#[tokio::test(start_paused = true)]
async fn a_fault_on_stop_preserves_disable_below_and_at_the_limit_until_explicit_enable() {
    for runtime in [Rust, Node] {
        for prior in [0, 2] {
            let world = running(runtime, prior).await;
            let before = snapshot(&world, ID);
            assert!(before.saved_on() && !before.can_retry());
            assert_eq!(world.kernel.apply_plugin_switch(&before, Disable).await, Ok(Disabled));
            assert!(world.trouble("last fault on stop"));
            disabled(&world, ID, Why::User, SwitchReason::User);
            let world = world.again().await;
            let off = disabled(&world, ID, Why::User, SwitchReason::User);
            assert_eq!(world.kernel.apply_plugin_switch(&off, Retry).await, Err(UserDisabled));
            assert_eq!(world.heard(ID, "\"start\""), prior + 1);
            world.fakes.script("clock", quiet);
            assert_eq!(
                world.kernel.apply_plugin_switch(&off, Enable).await,
                Ok(Enabled { written: true, start: SwitchStart::Requested })
            );
            world.up(ID).await;
            assert_eq!(world.heard(ID, "\"start\""), prior + 2);
            assert_eq!(saved(&world, ID), None);
            world.kernel.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_release_reports_the_error_then_recovers_to_the_saved_user_choice() {
    let world = running(Node, 2).await;
    let blocked = Arc::new(AtomicBool::new(true));
    let wait = blocked.clone();
    world.kernel.system_with_result("timer", move |_| {
        if wait.load(SeqCst) { Err("release failed".into()) } else { Ok(()) }
    }, |_| Ok(())).unwrap();
    let on = snapshot(&world, ID);
    assert_eq!(world.kernel.apply_plugin_switch(&on, Disable).await, Ok(DisabledCleanupFailed));
    assert!(world.trouble("last fault on stop"));
    assert!(matches!(world.kernel.status(ID), Some(Status::Broken { why }) if why.contains("release failed")));
    assert_eq!(saved(&world, ID), Some(Why::User));
    let broken = snapshot(&world, ID);
    assert_eq!(broken.off(), Some(SwitchReason::User));
    assert!(!broken.can_retry());
    assert_eq!(world.kernel.apply_plugin_switch(&broken, Retry).await, Err(UserDisabled));
    blocked.store(false, SeqCst);
    world.until(|w| matches!(w.kernel.status(ID), Some(Status::Off { .. }))).await;
    disabled(&world, ID, Why::User, SwitchReason::User);
    let world = world.again().await;
    disabled(&world, ID, Why::User, SwitchReason::User);
    assert_eq!(world.heard(ID, "\"start\""), 3);
    world.kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_fault_while_stopping_preserves_the_revocation_and_its_detail() {
    let world = running(Rust, 2).await;
    let why = Why::Revoked { detail: "withdrawn".into() };
    world.kernel.turn_off(ID, why.clone()).await.unwrap();
    assert!(world.trouble("last fault on stop"));
    disabled(&world, ID, why.clone(), SwitchReason::Revoked);
    let world = world.again().await;
    let off = disabled(&world, ID, why, SwitchReason::Revoked);
    for action in [Enable, Retry, Disable] {
        assert_eq!(world.kernel.apply_plugin_switch(&off, action).await, Err(Revoked));
    }
    assert_eq!(world.heard(ID, "\"start\""), 3);
    world.kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_fault_while_stopping_for_a_hunt_keeps_the_pause_temporary() {
    let world = running(Node, 2).await;
    world.kernel.begin_hunt().await.unwrap();
    assert!(world.trouble("last fault on stop"));
    assert_eq!(saved(&world, ID), None);
    assert_eq!(world.kernel.status(ID), Some(Status::Off { why: Some(Why::Paused) }));
    let world = world.again().await;
    let off = snapshot(&world, ID);
    assert!(off.hunted() && off.paused() && off.saved_on() && !off.can_retry());
    assert_eq!(world.kernel.apply_plugin_switch(&off, Retry).await, Err(Paused));
    assert_eq!(world.heard(ID, "\"start\""), 3);
    world.fakes.script("clock", quiet);
    world.kernel.end_hunt().await.unwrap();
    world.up(ID).await;
    world.kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn faults_saved_first_allow_retry_or_a_fresh_disable_only_for_the_original_id() {
    for action in [Retry, Disable] {
        let world = running(Node, 2).await;
        world.install(OTHER, "quiet", "").await;
        world.up(OTHER).await;
        world.kernel.turn_off(OTHER, Why::User).await.unwrap();
        let on = snapshot(&world, ID);
        world.fakes.end(ID, &Ending::Fault { fault: Fault::Memory, detail: "third fault".into() });
        world.until(|w| off_by_faults(w, ID)).await;
        let why = saved(&world, ID).unwrap();
        assert!(matches!(&why, Why::Faults { detail } if detail.contains("third fault")));
        disabled(&world, ID, why.clone(), SwitchReason::Faults);
        disabled(&world, OTHER, Why::User, SwitchReason::User);
        assert_eq!(world.kernel.apply_plugin_switch(&on, Disable).await, Err(Conflict));
        let world = world.again().await;
        let failed = disabled(&world, ID, why, SwitchReason::Faults);
        assert_eq!(world.heard(ID, "\"start\""), 3);
        world.fakes.script("clock", quiet);
        let receipt = world.kernel.apply_plugin_switch(&failed, action).await;
        if action == Retry {
            assert_eq!(receipt, Ok(Enabled { written: true, start: SwitchStart::Requested }));
            world.up(ID).await;
            assert_eq!(saved(&world, ID), None);
        } else {
            assert_eq!(receipt, Ok(Disabled));
            let old = disabled(&world, ID, Why::User, SwitchReason::User);
            install(&world, Rust, "quiet").await;
            let new = disabled(&world, ID, Why::User, SwitchReason::User);
            assert!(!old.same_installation(&new));
            assert_eq!(world.kernel.apply_plugin_switch(&old, Enable).await, Err(Conflict));
            assert_eq!(world.heard(ID, "\"start\""), 3);
        }
        disabled(&world, OTHER, Why::User, SwitchReason::User);
        let world = world.again().await;
        if action == Disable {
            disabled(&world, ID, Why::User, SwitchReason::User);
            assert_eq!(world.heard(ID, "\"start\""), 3);
        } else {
            world.up(ID).await;
            assert!(!snapshot(&world, ID).can_retry());
        }
        disabled(&world, OTHER, Why::User, SwitchReason::User);
        world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn failed_saves_do_not_claim_a_user_disable_or_persist_a_local_fault_stop() {
    let world = running(Rust, 2).await;
    let before = snapshot(&world, ID);
    let path = world.inside("roster.json");
    let backup = world.inside("original.json");
    fs::rename(&path, &backup).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(world.kernel.apply_plugin_switch(&before, Disable).await, Err(SaveFailed));
    assert_eq!(snapshot(&world, ID), before);
    assert_eq!(world.kernel.status(ID), Some(Status::Running));
    assert_eq!(world.heard(ID, "\"stop\""), 0);
    world.fakes.end(ID, &crash().unwrap_err());
    world.until(|w| off_by_faults(w, ID)).await;
    assert!(world.trouble("could not be written down"));
    let failed = snapshot(&world, ID);
    assert!(failed.saved_on() && failed.can_retry());
    fs::remove_dir(&path).unwrap();
    fs::rename(backup, path).unwrap();
    assert_eq!(saved(&world, ID), None);
    world.fakes.script("clock", quiet);
    let world = world.again().await;
    world.up(ID).await;
    assert!(snapshot(&world, ID).saved_on() && !snapshot(&world, ID).can_retry());
    assert_eq!(world.heard(ID, "\"start\""), 4);
    world.kernel.close().await;
}
