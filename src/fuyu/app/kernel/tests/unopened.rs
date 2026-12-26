mod fake;

use std::time::Duration;

use app_kernel::{Status, Which};
use fake::{World, plain, quiet};
use fuyu_api::{Closed, Frame, Inbound, Point, SignalKind, Surface, UserAct};
use serde_json::json;

const GIVER: &str = "provides = [\"giver/v1\"]";
const PAGE: &str = "points = [{ kind = \"island.page/v2\", id = \"p\", title = { zh = \"页\", en = \"P\" } }]\nsettings = [{ key = \"size\", kind = \"number\", title = { zh = \"大\", en = \"S\" }, default = 3 }]";
const COMMAND: &str = "[[commands]]\nid = \"go\"\ntitle = { zh = \"走\", en = \"Go\" }";
const TWO_MINUTES: Duration = Duration::from_secs(120);

fn limits() -> app_kernel::Limits {
    app_kernel::Limits::default()
}

fn giver() -> fake::Act {
    plain(&["giver/v1"], |message, out| {
        match message {
            Inbound::Start(_) => out.publish(
                "giver/v1",
                "offers",
                SignalKind::State,
                json!("offered"),
                None,
            ),
            Inbound::Call { id, .. } => {
                out.publish("giver/v1", "rang", SignalKind::Event, json!("ring"), Some(*id));
                out.done(*id, json!("given"));
            }
            _ => {}
        }
        Ok(())
    })
}

fn hearer() -> fake::Act {
    plain(&[], |message, out| {
        match message {
            Inbound::Start(_) => drop(out.watch("giver/v1", "rang", SignalKind::Event)),
            Inbound::Command { id, .. } => out.done(*id, json!("went")),
            _ => {}
        }
        Ok(())
    })
}

async fn resting(world: &World, id: &str) {
    tokio::time::sleep(Duration::from_secs(20)).await;
    assert_eq!(world.kernel.status(id), Some(Status::Idle), "{id}");
    assert_eq!(world.fakes.running(id), 0, "{id}");
}

async fn stays(world: &World, id: &str) {
    tokio::time::sleep(TWO_MINUTES).await;
    assert_eq!(world.kernel.status(id), Some(Status::Running), "{id}");
}

async fn with(id: &str, script: &str, make: fn() -> fake::Act, more: &str) -> World {
    let world = World::with(limits());
    world.fakes.script(script, make);
    world.install(id, script, more).await;
    world.up(id).await;
    world
}

#[tokio::test(start_paused = true)]
async fn what_nobody_opened_rests_soon_after_fuyu_starts_and_what_is_open_does_not() {
    let world = World::with(limits());
    world.fakes.script("quiet", quiet);
    world.install("@a/shut", "quiet", PAGE).await;
    world.install("@a/open", "quiet", PAGE).await;
    world.kernel.close().await;
    let world = World::at(world.home.clone(), world.fakes.clone(), limits());
    world.kernel.start(Which::All).await;
    world.up("@a/shut").await;
    world.up("@a/open").await;
    world.kernel.visible("@a/open", Surface::page("p"), true);
    resting(&world, "@a/shut").await;
    world.kernel.visible("@a/open", Surface::page("p"), false);
    stays(&world, "@a/open").await;
    tokio::time::sleep(Duration::from_secs(600)).await;
    assert_eq!(world.kernel.status("@a/open"), Some(Status::Idle));
}

#[tokio::test(start_paused = true)]
async fn the_first_opening_of_a_resting_plugin_draws_and_keeps_it_for_the_usual_time() {
    let world = with("@a/page", "quiet", quiet, PAGE).await;
    resting(&world, "@a/page").await;
    world.kernel.visible("@a/page", Surface::page("p"), true);
    let drawn = world
        .kernel
        .render("@a/page", Surface::page("p"), Frame::default())
        .await;
    assert_eq!(drawn.unwrap(), serde_json::to_vec(&fake::page()).unwrap());
    world.kernel.visible("@a/page", Surface::page("p"), false);
    stays(&world, "@a/page").await;
}

#[tokio::test(start_paused = true)]
async fn the_first_click_on_a_bar_and_a_banner_button_reach_a_resting_plugin_once() {
    for point in [Point::Collapsed, Point::Banner] {
        let world = with("@a/bar", "quiet", quiet, "").await;
        resting(&world, "@a/bar").await;
        let act = UserAct {
            value: Some(json!("pressed")),
            ..UserAct::default()
        };
        world.kernel.act("@a/bar", Surface::new(point, "b"), act);
        world
            .until(|world| world.heard("@a/bar", "pressed") == 1)
            .await;
        stays(&world, "@a/bar").await;
        assert_eq!(world.heard("@a/bar", "pressed"), 1);
    }
}

#[tokio::test(start_paused = true)]
async fn dismissing_the_banner_of_a_resting_plugin_reaches_it() {
    let world = with("@a/bar", "quiet", quiet, "").await;
    resting(&world, "@a/bar").await;
    let banner = Surface::new(Point::Banner, "b");
    world.kernel.closed("@a/bar", banner, Closed::Dismissed);
    world
        .until(|world| world.heard("@a/bar", "dismissed") == 1)
        .await;
}

#[tokio::test(start_paused = true)]
async fn the_first_command_or_hotkey_runs_in_a_resting_plugin() {
    let world = with("@a/hearer", "hearer", hearer, COMMAND).await;
    resting(&world, "@a/hearer").await;
    let answer = world.kernel.command("@a/hearer", "go", None).await;
    assert_eq!(answer.unwrap(), b"\"went\"");
    assert_eq!(world.heard("@a/hearer", "\"command\""), 1);
}

#[tokio::test(start_paused = true)]
async fn another_plugin_calling_a_resting_one_waits_until_it_is_up() {
    let world = with("@a/giver", "giver", giver, GIVER).await;
    resting(&world, "@a/giver").await;
    let given = world.call("giver/v1", "give", json!(null)).await;
    assert_eq!(given.unwrap(), json!("given"));
}

#[tokio::test(start_paused = true)]
async fn an_event_wakes_a_resting_plugin_which_then_stays_for_the_usual_time() {
    let world = with("@a/giver", "giver", giver, GIVER).await;
    world.fakes.script("hearer", hearer);
    world.install("@a/hearer", "hearer", "").await;
    world.up("@a/hearer").await;
    resting(&world, "@a/hearer").await;
    world.call("giver/v1", "give", json!(null)).await.unwrap();
    world
        .until(|world| world.heard("@a/hearer", "\"ring\"") == 1)
        .await;
    stays(&world, "@a/hearer").await;
    assert_eq!(world.heard("@a/hearer", "\"ring\""), 1);
}

#[tokio::test(start_paused = true)]
async fn what_a_resting_plugin_offered_is_still_there_for_those_who_look() {
    let world = with("@a/giver", "giver", giver, GIVER).await;
    resting(&world, "@a/giver").await;
    world.fakes.script("looks", || {
        plain(&[], |message, out| {
            if let Inbound::Start(_) = message {
                out.watch("giver/v1", "offers", SignalKind::State);
            }
            Ok(())
        })
    });
    world.install("@a/looks", "looks", "").await;
    world
        .until(|world| world.heard("@a/looks", "\"offered\"") == 1)
        .await;
    assert_eq!(world.fakes.running("@a/giver"), 0);
}

#[tokio::test(start_paused = true)]
async fn a_plugin_still_at_work_is_left_alone_and_rests_once_it_is_done() {
    let world = World::with(limits());
    world.fakes.script("slow", || {
        plain(&["slow/v1"], |message, _| {
            let _ = message;
            Ok(())
        })
    });
    world.fakes.script("moves", || {
        plain(&[], |message, out| {
            if let Inbound::Start(_) = message {
                out.call("slow/v1", "read", json!(null), None);
            }
            Ok(())
        })
    });
    world
        .install("@a/slow", "slow", "provides = [\"slow/v1\"]")
        .await;
    world.install("@a/moves", "moves", "").await;
    world.up("@a/moves").await;
    tokio::time::sleep(Duration::from_secs(18)).await;
    assert_eq!(world.kernel.status("@a/moves"), Some(Status::Running));
    tokio::time::sleep(Duration::from_secs(25)).await;
    assert_eq!(world.kernel.status("@a/moves"), Some(Status::Idle));
}

#[tokio::test(start_paused = true)]
async fn an_update_being_put_in_is_not_cut_short_by_the_rest() {
    let world = with("@a/page", "quiet", quiet, PAGE).await;
    resting(&world, "@a/page").await;
    let next = world.package("@a/page", "1.1.0", "quiet", PAGE);
    world
        .kernel
        .install(next, false, app_kernel::Patience::User)
        .await
        .unwrap();
    let there = world.kernel.plugins();
    let one = there.iter().find(|one| &*one.id == "@a/page").unwrap();
    assert_eq!(one.manifest.as_ref().unwrap().version.to_string(), "1.1.0");
    assert!(matches!(one.status, Status::Running | Status::Idle));
    assert!(
        world
            .kernel
            .render("@a/page", Surface::page("p"), Frame::default())
            .await
            .is_ok()
    );
}
