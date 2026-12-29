mod board;

use std::sync::atomic::Ordering;

use app_kernel::{Patience, Why};
use fuyu_api::PluginRuntime::{self, Node, Rust};

use super::{PluginRecord, PluginState, PluginStates, Status, WidgetSource::*, capture, compare};
use crate::offer::fake::{self, World};

const FIRST: &str = "@one/time";
const SECOND: &str = "@two/time";
const PAIR: [(&str, PluginRuntime); 2] = [(FIRST, Rust), (SECOND, Node)];
const CLOCK: &str = "clock";

async fn install(world: &World, id: &str, runtime: PluginRuntime, script: &str, widget: &str) {
    world.fakes.script(script, fake::quiet);
    let manifest = format!(r#"runtime = "{}"
points = [{{ kind = "widget/v2", id = "{widget}", title = {{ zh = "钟", en = "Clock" }}, sizes = ["s"], settings = true }}]"#, runtime.as_str());
    let folder = world.package(id, "1.0.0", script, &manifest);
    if runtime == Node {
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(id).await;
}

async fn pair() -> World {
    let world = World::new();
    world.fakes.node.store(true, Ordering::SeqCst);
    for (id, runtime) in PAIR {
        install(&world, id, runtime, "first", CLOCK).await;
    }
    world
}

fn changed(states: &PluginStates, id: &str, edit: impl FnOnce(&mut PluginState)) -> PluginStates {
    let mut next = states.clone();
    let PluginRecord::Installed(owner) = next.get_mut(id).unwrap() else { panic!() };
    edit(owner);
    next
}

#[tokio::test]
async fn only_ready_owners_authorize_live_cards_and_idle_is_still_ready() {
    let world = pair().await;
    let kernel = &world.kernel;
    let plugins = kernel.plugins();
    let states = kernel.plugin_states();
    let frame = capture(&plugins, states.clone());
    for (id, _) in PAIR {
        let idle = changed(&states, id, |owner| owner.status = Some(Status::Idle));
        assert_eq!(compare(&frame, &idle, id, CLOCK, false), SamePackage);
        assert_eq!(compare(&capture(&plugins, idle), &states, id, CLOCK, false), SamePackage);
        assert_eq!(compare(&frame, &states, id, CLOCK, true), Unknown);
        assert_eq!(compare(&frame, &states, id, "old", false), Unknown);
        assert_eq!(compare(&frame, &states, id, "old", true), Missing);
        for status in [
            None,
            Some(Status::Starting),
            Some(Status::Updating),
            Some(Status::Broken { why: String::new() }),
            Some(Status::Waiting { why: String::new() }),
            Some(Status::Off { why: None }),
        ] {
            let during = changed(&states, id, |owner| owner.status = status.clone());
            assert_eq!(compare(&frame, &during, id, CLOCK, false), Unknown, "{status:?}");
            assert_eq!(compare(&during, &during, id, CLOCK, true), Unknown, "{status:?}");
            if let Some(status) = status {
                let mut old = plugins.clone();
                old.iter_mut().find(|p| p.id.as_ref() == id).unwrap().status = status;
                assert_eq!(compare(&capture(&old, states.clone()), &states, id, CLOCK, false), Unknown);
            }
        }
        for blocked in [
            changed(&states, id, |owner| owner.update_pending = true),
            changed(&states, id, |owner| owner.paused = true),
            changed(&states, id, |owner| owner.off = Some(Why::User)),
            changed(&states, id, |owner| owner.runtime_blocked = true),
            changed(&states, id, |owner| owner.version = None),
        ] {
            assert_eq!(compare(&frame, &blocked, id, CLOCK, false), Unknown);
            assert_eq!(compare(&capture(&plugins, blocked), &states, id, CLOCK, false), Unknown);
        }
    }
    kernel.close().await;
}

#[tokio::test]
async fn missing_needs_agreement_even_when_there_is_no_kind_to_compare() {
    let world = pair().await;
    let kernel = &world.kernel;
    let plugins = kernel.plugins();
    let states = kernel.plugin_states();
    let absent = PluginStates::new();
    for (id, _) in PAIR {
        assert_eq!(compare(&absent, &absent, id, CLOCK, true), Missing);
        assert_eq!(compare(&absent, &absent, id, CLOCK, false), Unknown);
        let skipped = PluginStates::from([(id.to_owned(), PluginRecord::Unknown)]);
        for uncertain in [
            capture(&plugins, absent.clone()),
            capture(&[], states.clone()),
            capture(&[], skipped),
        ] {
            assert_eq!(compare(&uncertain, &absent, id, CLOCK, true), Unknown);
            assert_eq!(compare(&absent, &uncertain, id, CLOCK, true), Unknown);
            assert_eq!(compare(&uncertain, &states, id, "old", true), Unknown);
        }
        let mut unreadable = plugins.clone();
        unreadable.iter_mut().find(|p| p.id.as_ref() == id).unwrap().manifest = None;
        let unknown = capture(&unreadable, states.clone());
        assert_eq!(compare(&unknown, &states, id, CLOCK, false), Unknown);
        assert_eq!(compare(&unknown, &states, id, "old", true), Unknown);

        let hidden = changed(&states, id, |owner| owner.status = Some(Status::NotNeeded));
        assert_eq!(compare(&hidden, &hidden, id, CLOCK, true), Missing);
        assert_eq!(compare(&hidden, &states, id, CLOCK, true), Unknown);
        let paused = changed(&states, id, |owner| {
            owner.paused = true;
            owner.status = Some(Status::Off { why: Some(Why::Paused) });
        });
        assert_eq!(compare(&paused, &paused, id, CLOCK, true), Missing);
        assert_eq!(compare(&states, &paused, id, CLOCK, false), Unknown);
        kernel.turn_off(id, Why::User).await.unwrap();
        let off = capture(&kernel.plugins(), kernel.plugin_states());
        assert_eq!(compare(&off, &kernel.plugin_states(), id, CLOCK, true), Missing);
        assert_eq!(compare(&states, &off, id, CLOCK, false), Unknown);
        assert_eq!(compare(&off, &absent, id, CLOCK, true), Unknown);
        kernel.turn_on(id).await.unwrap();
        world.up(id).await;
        assert_eq!(compare(&off, &kernel.plugin_states(), id, CLOCK, true), Unknown);
    }
    kernel.close().await;
}

#[tokio::test]
async fn neither_redeclaration_nor_reinstall_can_reuse_the_painted_owner() {
    let world = pair().await;
    let kernel = &world.kernel;
    for (id, runtime) in PAIR {
        let original = capture(&kernel.plugins(), kernel.plugin_states());
        install(&world, id, runtime, "withdrawn", "timer").await;
        let withdrawn = capture(&kernel.plugins(), kernel.plugin_states());
        assert_eq!(compare(&original, &withdrawn, id, CLOCK, false), Unknown);
        assert_eq!(compare(&withdrawn, &withdrawn, id, CLOCK, true), Missing);
        install(&world, id, runtime, "still-withdrawn", "timer").await;
        assert_eq!(compare(&withdrawn, &kernel.plugin_states(), id, CLOCK, true), Unknown);
        install(&world, id, runtime, "returned", CLOCK).await;
        let returned = kernel.plugin_states();
        assert_eq!(compare(&original, &returned, id, CLOCK, false), Unknown);
        assert_eq!(compare(&withdrawn, &returned, id, CLOCK, true), Unknown);
        kernel.uninstall(id, true).await.unwrap();
        install(&world, id, runtime, "again", CLOCK).await;
        let again = kernel.plugin_states();
        assert_eq!(compare(&returned, &again, id, CLOCK, false), Unknown);
    }
    kernel.close().await;
}
