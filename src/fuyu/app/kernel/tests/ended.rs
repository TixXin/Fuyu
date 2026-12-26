mod fake;

use std::sync::{Arc, Mutex};

use app_kernel::{Ctx, Why};
use fake::{World, echo, lock};
use fuyu_api::Failure;
use serde_json::json;

const ECHO: &str = "provides = [\"echo/v1\"]";

fn watched(world: &World) -> Arc<Mutex<Vec<String>>> {
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let (ended, released) = (Arc::clone(&seen), Arc::clone(&seen));
    let start = move |ctx: &mut Ctx| {
        ctx.run_ended(move |plugin| lock(&ended).push(format!("ended {plugin}")));
        Ok(())
    };
    let release = move |plugin: &str| lock(&released).push(format!("released {plugin}"));
    world.kernel.system("keys", release, start).unwrap();
    seen
}

#[tokio::test(start_paused = true)]
async fn a_capability_hears_that_a_run_ended_when_the_plugin_crashes_is_replaced_or_turned_off() {
    let world = World::new();
    world.fakes.script("echo", echo);
    let seen = watched(&world);
    world.install("@a/echo", "echo", ECHO).await;
    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
    lock(&seen).clear();

    let crashed = world.call("echo/v1", "crash", json!(1)).await;
    assert!(crashed.unwrap_err().is(Failure::PEER_GONE));
    assert_eq!(*lock(&seen), ["ended @a/echo"]);

    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
    lock(&seen).clear();
    world.install("@a/echo", "echo", ECHO).await;
    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
    assert!(lock(&seen).iter().any(|one| one == "ended @a/echo"));
    assert!(!lock(&seen).iter().any(|one| one.starts_with("released")));

    lock(&seen).clear();
    world.kernel.turn_off("@a/echo", Why::User).await.unwrap();
    assert_eq!(*lock(&seen), ["ended @a/echo", "released @a/echo"]);
}
