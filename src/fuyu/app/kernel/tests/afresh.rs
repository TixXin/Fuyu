mod fake;

use std::time::Duration;

use app_kernel::Status;
use fake::{Act, World, crash, plain};
use fuyu_api::{Inbound, Outbound, Surface};
use serde_json::json;

const KEEPER: &str = "provides = [\"keep/v1\"]\npoints = [{ kind = \"island.page/v2\", id = \"p\", title = { zh = \"页\", en = \"P\" } }]";

fn keeper() -> Act {
    let mut slow = None;
    plain(&["keep/v1"], move |message, out| {
        if let Inbound::Call { id, method, .. } = message {
            match method.as_str() {
                "ask" => out.said.push(Outbound::Afresh { wanted: true }),
                "take-back" => out.said.push(Outbound::Afresh { wanted: false }),
                "keep" => out.keep(json!("kept")),
                "crash" => return crash(),
                "slow" => {
                    slow = Some(*id);
                    return Ok(());
                }
                "finish" => {
                    if let Some(slow) = slow.take() {
                        out.done(slow, json!(null));
                    }
                }
                _ => {}
            }
            let state = out.state.clone();
            out.done(*id, state);
        }
        Ok(())
    })
}

async fn world() -> World {
    let world = World::new();
    world.fakes.script("keeper", keeper);
    world.install("@a/keeper", "keeper", KEEPER).await;
    world.up("@a/keeper").await;
    world
}

fn starts(world: &World) -> usize {
    world.heard("@a/keeper", "\"start\"")
}

async fn say(world: &World, method: &str) -> serde_json::Value {
    world.call("keep/v1", method, json!(null)).await.unwrap()
}

async fn a_while(world: &World) {
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(world.kernel.status("@a/keeper"), Some(Status::Running));
}

#[tokio::test(start_paused = true)]
async fn a_plugin_that_asks_is_started_afresh_once_and_keeps_its_state() {
    let world = world().await;
    say(&world, "keep").await;
    say(&world, "ask").await;
    a_while(&world).await;
    assert_eq!(starts(&world), 2);
    assert_eq!(world.heard("@a/keeper", "\"stop\""), 1);
    assert_eq!(say(&world, "say").await, json!("kept"));
    for _ in 0..3 {
        say(&world, "ask").await;
        a_while(&world).await;
    }
    assert_eq!(starts(&world), 2);
}

#[tokio::test(start_paused = true)]
async fn it_waits_until_nobody_looks_at_its_page() {
    let world = world().await;
    let page = Surface::page("p");
    world.kernel.visible("@a/keeper", page.clone(), true);
    say(&world, "ask").await;
    tokio::time::sleep(Duration::from_secs(1200)).await;
    assert_eq!(starts(&world), 1);
    world.kernel.visible("@a/keeper", page, false);
    a_while(&world).await;
    assert_eq!(starts(&world), 2);
}

#[tokio::test(start_paused = true)]
async fn it_waits_for_what_is_still_being_done() {
    let world = world().await;
    let slow = world.call("keep/v1", "slow", json!(null));
    let rest = async {
        say(&world, "ask").await;
        a_while(&world).await;
        assert_eq!(starts(&world), 1);
        say(&world, "finish").await;
    };
    let (slow, ()) = tokio::join!(slow, rest);
    slow.unwrap();
    a_while(&world).await;
    assert_eq!(starts(&world), 2);
}

#[tokio::test(start_paused = true)]
async fn an_ask_taken_back_is_not_followed() {
    let world = world().await;
    let page = Surface::page("p");
    world.kernel.visible("@a/keeper", page.clone(), true);
    say(&world, "ask").await;
    say(&world, "take-back").await;
    world.kernel.visible("@a/keeper", page, false);
    a_while(&world).await;
    assert_eq!(starts(&world), 1);
}

#[tokio::test(start_paused = true)]
async fn an_ask_dies_with_the_run_that_made_it() {
    let world = world().await;
    let page = Surface::page("p");
    world.kernel.visible("@a/keeper", page.clone(), true);
    say(&world, "ask").await;
    world
        .call("keep/v1", "crash", json!(null))
        .await
        .unwrap_err();
    a_while(&world).await;
    assert_eq!(starts(&world), 2);
    world.kernel.visible("@a/keeper", page, false);
    a_while(&world).await;
    assert_eq!(starts(&world), 2);
}

#[tokio::test(start_paused = true)]
async fn a_call_made_while_it_starts_afresh_is_answered() {
    let world = world().await;
    say(&world, "keep").await;
    let (asked, said) = tokio::join!(say(&world, "ask"), say(&world, "say"));
    assert_eq!((asked, said), (json!("kept"), json!("kept")));
    a_while(&world).await;
    assert_eq!(
        (starts(&world), say(&world, "say").await),
        (2, json!("kept"))
    );
}
