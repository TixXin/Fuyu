use std::{
    fs,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
};

use app_kernel::{
    News, Patience, Status,
    SwitchAction::{Disable, Enable},
    SwitchError::{Busy, Conflict, NotInstalled},
    SwitchOutcome::{DisabledCleanupFailed, Enabled},
    SwitchSnapshot,
    SwitchStart::{NotNeeded, Requested, RuntimeBlocked},
    Why,
};
use app_shell_ui::{Deed, Host};
use fuyu_api::{Inbound, PluginRuntime::{self, Node, Rust}};
use gpui::TestAppContext;
use serde_json::Value;
use tokio::runtime::Builder;

use super::{Bridge, World};
use crate::offer::fake::{lock, plain};

mod surfaces;
mod tray;
mod view;

const RUST: &str = "@north/clock";
const NODE: &str = "@south/clock";
const TARGETS: [(&str, PluginRuntime, &str); 2] = [(RUST, Rust, NODE), (NODE, Node, RUST)];
const PAGE: &str = r#"points = [{ kind = "island.page/v2", id = "main", title = { zh = "钟", en = "Clock" } }]"#;

async fn install(world: &World, id: &str, runtime: PluginRuntime, script: &str) {
    world.fakes.script(script, || plain(&[], |message, out| {
        if let Inbound::Command { id, .. } = message {
            out.done(*id, Value::Null);
        }
        Ok(())
    }));
    let folder = package(world, id, runtime, script, PAGE);
    world.kernel.install(folder, false, Patience::User).await.unwrap();
}

fn package(world: &World, id: &str, runtime: PluginRuntime, script: &str, points: &str) -> std::path::PathBuf {
    let more = format!("runtime = \"{}\"\n{points}", runtime.as_str());
    let folder = world.package(id, "1.0.0", script, &more);
    if runtime == Node {
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    folder
}

async fn pair() -> (World, Rc<Bridge>) {
    let world = World::new();
    world.fakes.node.store(true, SeqCst);
    for (id, runtime, _) in TARGETS {
        install(&world, id, runtime, "first").await;
        world.up(id).await;
    }
    let (bridge, _) = Bridge::new(true);
    bridge.kernel.replace(Some(world.kernel.clone()));
    (world, bridge)
}

fn snapshot(world: &World, id: &str) -> SwitchSnapshot {
    world.kernel.plugins_with_switches().into_iter()
        .find_map(|(_, snapshot)| (snapshot.id() == id).then_some(snapshot)).unwrap()
}

fn roster(world: &World) -> Vec<u8> {
    fs::read(world.inside("roster.json")).unwrap()
}

fn saved(world: &World, id: &str) -> Option<Why> {
    let data: Value = serde_json::from_slice(&roster(world)).unwrap();
    let entry = &data["plugins"][id];
    assert!(entry.is_object());
    serde_json::from_value(entry["off"].clone()).unwrap()
}

fn activity(world: &World, id: &str) -> (usize, usize, usize) {
    let changes = lock(&world.news).iter()
        .filter(|news| matches!(news, News::Status { plugin, .. } if &**plugin == id))
        .count();
    (world.heard(id, "\"start\""), world.heard(id, "\"stop\""), changes)
}

#[derive(Debug, PartialEq)]
struct Mark {
    roster: Vec<u8>,
    launches: usize,
    refreshes: usize,
    rust: (usize, usize, usize),
    node: (usize, usize, usize),
}

fn mark(world: &World) -> Mark {
    let refreshes = lock(&world.news).iter().filter(|news| matches!(news, News::Plugins)).count();
    Mark {
        roster: roster(world),
        launches: world.fakes.launches.load(SeqCst),
        refreshes,
        rust: activity(world, RUST),
        node: activity(world, NODE),
    }
}

fn fault() -> Why {
    Why::Faults { detail: "startup failed".into() }
}

#[gpui::test]
fn broken_after_disable_only_resumes_cleanup_until_explicit_enable(cx: &mut TestAppContext) {
    let runtime = Builder::new_current_thread().enable_all().start_paused(true).build().unwrap();
    for (id, _, other) in TARGETS {
        let (world, bridge) = runtime.block_on(pair());
        let untouched = activity(&world, other);
        let blocked = Arc::new(AtomicBool::new(true));
        let attempts = Arc::new(AtomicUsize::new(0));
        let (wait, count) = (blocked.clone(), attempts.clone());
        world.kernel.system_with_result("timer", move |plugin| {
            if plugin == id {
                count.fetch_add(1, SeqCst);
                if wait.load(SeqCst) {
                    return Err("release failed".into());
                }
            }
            Ok(())
        }, |_| Ok(())).unwrap();
        let result = runtime.block_on(world.kernel.apply_plugin_switch(&snapshot(&world, id), Disable));
        assert_eq!(result, Ok(DisabledCleanupFailed));
        assert_eq!(saved(&world, id), Some(Why::User));
        assert!(matches!(world.kernel.status(id), Some(Status::Broken { .. })));
        let before = mark(&world);
        blocked.store(false, SeqCst);
        assert!(bridge.prepare_retry(id).is_none());
        cx.update(|cx| bridge.told(Deed::Retry { plugin: id.into() }, cx));
        cx.run_until_parked();
        assert_eq!(attempts.load(SeqCst), 1);
        assert_eq!(mark(&world), before);

        runtime.block_on(world.until(|w| w.kernel.status(id) == Some(Status::Off { why: Some(Why::User) })));
        cx.run_until_parked();
        assert_eq!(attempts.load(SeqCst), 2);
        assert!(bridge.prepare_retry(id).is_none());
        assert_eq!(roster(&world), before.roster);
        assert_eq!(world.fakes.launches.load(SeqCst), before.launches);
        assert_eq!(world.heard(id, "\"start\""), 1);
        let result = runtime.block_on(world.kernel.apply_plugin_switch(&snapshot(&world, id), Enable));
        assert_eq!(result, Ok(Enabled { written: true, start: Requested }));
        runtime.block_on(world.up(id));
        assert_eq!(saved(&world, id), None);
        assert_eq!(world.heard(id, "\"start\""), 2);
        assert_eq!(activity(&world, other), untouched);
        runtime.block_on(world.kernel.close());
    }
}

#[tokio::test]
async fn a_queued_retry_cannot_undo_a_later_disable_pause_or_revocation() {
    for (id, _, other) in TARGETS {
        for why in [Why::User, Why::Paused, Why::Revoked { detail: "withdrawn".into() }] {
            let (world, bridge) = pair().await;
            let untouched = activity(&world, other);
            world.kernel.turn_off(id, fault()).await.unwrap();
            let queued = bridge.prepare_retry(id).unwrap();
            world.kernel.turn_off(id, why.clone()).await.unwrap();
            let before = mark(&world);
            assert_eq!(queued.await, Err(Conflict));
            assert!(bridge.prepare_retry(id).is_none());
            assert_eq!(saved(&world, id), Some(why));
            assert_eq!(mark(&world), before);
            assert_eq!(activity(&world, other), untouched);
            world.kernel.close().await;
        }
    }
}

#[tokio::test]
async fn a_retry_does_not_transfer_to_an_equally_faulty_same_version_installation() {
    for (id, runtime, other) in TARGETS {
        let (world, bridge) = pair().await;
        let untouched = activity(&world, other);
        world.kernel.turn_off(id, fault()).await.unwrap();
        let first = snapshot(&world, id);
        let overwritten = bridge.prepare_retry(id).unwrap();
        install(&world, id, runtime, "overwrite").await;
        world.up(id).await;
        world.kernel.turn_off(id, fault()).await.unwrap();
        let second = snapshot(&world, id);
        assert!(!first.same_installation(&second) && second.can_retry());
        let before = mark(&world);
        assert_eq!(overwritten.await, Err(Conflict));
        assert_eq!(mark(&world), before);

        let removed = bridge.prepare_retry(id).unwrap();
        let replaced = bridge.prepare_retry(id).unwrap();
        world.kernel.uninstall(id, true).await.unwrap();
        let before = mark(&world);
        assert_eq!(removed.await, Err(NotInstalled));
        assert!(bridge.prepare_retry(id).is_none());
        assert_eq!(mark(&world), before);

        install(&world, id, runtime, "reinstall").await;
        world.up(id).await;
        world.kernel.turn_off(id, fault()).await.unwrap();
        let third = snapshot(&world, id);
        assert!(!second.same_installation(&third) && third.can_retry());
        let before = mark(&world);
        assert_eq!(replaced.await, Err(Conflict));
        assert_eq!(mark(&world), before);
        assert_eq!(saved(&world, id), Some(fault()));
        assert_eq!(activity(&world, other), untouched);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn a_busy_retry_stops_and_only_one_fresh_retry_can_clear_faults() {
    for (id, _, other) in TARGETS {
        let (world, bridge) = pair().await;
        assert!(bridge.prepare_retry(id).is_none());
        let untouched = activity(&world, other);
        world.kernel.turn_off(id, fault()).await.unwrap();
        let before = mark(&world);
        let held = world.kernel.prepare_backup().await.unwrap().unwrap();
        assert_eq!(bridge.prepare_retry(id).unwrap().await, Err(Busy));
        drop(held);
        assert_eq!(mark(&world), before);

        let first = bridge.prepare_retry(id).unwrap();
        let again = bridge.prepare_retry(id).unwrap();
        let (a, b) = tokio::join!(first, again);
        let requested = Ok(Enabled { written: true, start: Requested });
        assert!((a, b) == (requested, Err(Conflict)) || (b, a) == (requested, Err(Conflict)));
        world.up(id).await;
        assert_eq!(saved(&world, id), None);
        assert_eq!(world.heard(id, "\"start\""), 2);
        assert_eq!(world.fakes.launches.load(SeqCst), before.launches + 1);
        assert_eq!(mark(&world).refreshes, before.refreshes + 1);
        assert!(bridge.prepare_retry(id).is_none());
        assert_eq!(activity(&world, other), untouched);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn missing_node_stays_blocked_and_an_active_hunt_invalidates_a_pending_request() {
    let (world, bridge) = pair().await;
    let untouched = activity(&world, RUST);
    world.kernel.turn_off(NODE, fault()).await.unwrap();
    world.fakes.node.store(false, SeqCst);
    let result = bridge.prepare_retry(NODE).unwrap().await;
    assert_eq!(result, Ok(Enabled { written: true, start: RuntimeBlocked }));
    assert_eq!(saved(&world, NODE), None);
    assert!(matches!(world.kernel.status(NODE), Some(Status::Broken { .. })));
    let before = mark(&world);
    let result = bridge.prepare_retry(NODE).unwrap().await;
    assert_eq!(result, Ok(Enabled { written: false, start: RuntimeBlocked }));
    assert_eq!(roster(&world), before.roster);
    assert_eq!(world.fakes.launches.load(SeqCst), before.launches);
    assert_eq!(world.heard(NODE, "\"start\""), 1);
    assert_eq!(activity(&world, RUST), untouched);

    let queued = bridge.prepare_retry(NODE).unwrap();
    world.kernel.begin_hunt().await.unwrap();
    assert!(snapshot(&world, NODE).hunted());
    world.fakes.node.store(true, SeqCst);
    let paused = mark(&world);
    assert!(bridge.prepare_retry(NODE).is_none());
    assert_eq!(queued.await, Err(Conflict));
    assert_eq!(mark(&world), paused);
    world.kernel.end_hunt().await.unwrap();
    world.kernel.close().await;
}

#[tokio::test]
async fn a_retry_that_does_not_meet_the_start_condition_never_launches() {
    let world = World::new();
    world.fakes.node.store(true, SeqCst);
    install(&world, NODE, Node, "neighbor").await;
    world.up(NODE).await;
    world.install(RUST, "waiting", r#"
start_if = "setting:place"
settings = [{ key = "place", kind = "folder", title = { zh = "目录", en = "Folder" }, default = "" }]
"#).await;
    assert_eq!(world.kernel.status(RUST), Some(Status::NotNeeded));
    world.kernel.turn_off(RUST, fault()).await.unwrap();
    let (bridge, _) = Bridge::new(true);
    assert!(bridge.prepare_retry(RUST).is_none());
    bridge.kernel.replace(Some(world.kernel.clone()));
    let before = mark(&world);
    let result = bridge.prepare_retry(RUST).unwrap().await;
    assert_eq!(result, Ok(Enabled { written: true, start: NotNeeded }));
    assert_eq!(world.kernel.status(RUST), Some(Status::NotNeeded));
    assert_eq!(saved(&world, RUST), None);
    assert!(bridge.prepare_retry(RUST).is_none());
    assert_eq!(world.fakes.launches.load(SeqCst), before.launches);
    assert_eq!(activity(&world, NODE), before.node);
    world.kernel.close().await;
}
