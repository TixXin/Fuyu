mod fake;

use std::{fs, sync::Arc, time::Duration};

use app_kernel::{Holder, Patience, Status, Why};
use fake::{World, echo, plain};
use fuyu_api::Failure;
use serde_json::json;
use tokio::task::JoinHandle;

const ID: &str = "@a/echo";
const ECHO: &str = "provides = [\"echo/v1\"]";

async fn busy() -> (World, JoinHandle<Result<Vec<u8>, Failure>>) {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.install(ID, "echo", ECHO).await;
    world.up(ID).await;
    let call = tokio::spawn(world.kernel.call(
        "echo/v1",
        "never",
        b"1".to_vec(),
        Duration::from_secs(300),
    ));
    world.until(|world| world.heard(ID, "never") == 1).await;
    (world, call)
}

fn update(world: &World, version: &str, patience: Patience) -> JoinHandle<Result<Arc<str>, String>> {
    let folder = world.package(ID, version, "echo", ECHO);
    let kernel = Arc::clone(&world.kernel);
    tokio::spawn(async move { kernel.install(folder, false, patience).await })
}

fn present(world: &World, prefix: &str) -> bool {
    fs::read_dir(world.inside("packages/@a/echo"))
        .unwrap()
        .flatten()
        .any(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
}

#[tokio::test(start_paused = true)]
async fn turning_off_or_removing_a_busy_plugin_cancels_the_waiting_update() {
    for why in [Some(Why::User), Some(Why::Revoked { detail: "bad".into() }), None] {
        let (world, call) = busy().await;
        let waiting = update(&world, "2.0.0", Patience::Background);
        world.until(|world| present(world, "2.0.0-")).await;
        assert!(!waiting.is_finished());
        let stop = async {
            match &why {
                Some(why) => world.kernel.turn_off(ID, why.clone()).await,
                None => world.kernel.uninstall(ID, false).await,
            }
        };
        tokio::time::timeout(Duration::from_secs(5), stop).await.unwrap().unwrap();
        assert!(waiting.await.unwrap().is_err());
        assert!(call.await.unwrap().unwrap_err().is(Failure::PEER_GONE));
        assert_eq!(world.fakes.running(ID), 0);
        if why.is_some() {
            assert_eq!(world.kernel.status(ID), Some(Status::Off { why }));
            assert_eq!(world.kernel.plugins()[0].version, "1.0.0");
            assert!(!present(&world, "2.0.0-"));
        } else {
            assert!(world.kernel.plugins().is_empty());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_user_update_can_take_over_from_a_waiting_background_update() {
    let (world, call) = busy().await;
    let waiting = update(&world, "2.0.0", Patience::Background);
    world.until(|world| present(world, "2.0.0-")).await;
    let manual = update(&world, "3.0.0", Patience::User);
    tokio::time::timeout(Duration::from_secs(15), manual).await.unwrap().unwrap().unwrap();
    assert!(waiting.await.unwrap().is_err());
    assert!(call.await.unwrap().unwrap_err().is(Failure::PEER_GONE));
    assert_eq!(world.kernel.plugins()[0].version, "3.0.0");
    assert_eq!(world.kernel.snapshots(ID).len(), 1);
}

#[tokio::test(start_paused = true)]
async fn cleaning_up_after_one_install_spares_the_next_package_in_line() {
    let (world, call) = busy().await;
    let first = update(&world, "2.0.0", Patience::User);
    world.until(|world| present(world, "2.0.0-")).await;
    let second = update(&world, "3.0.0", Patience::User);
    world.until(|world| {
        present(world, "3.0.0-") || fs::read_dir(world.inside("packages/.staging"))
            .unwrap()
            .flatten()
            .any(|entry| entry.path().join("plugin.wasm").is_file())
    }).await;
    assert!(!first.is_finished());
    call.abort();
    first.await.unwrap().unwrap();
    second.await.unwrap().unwrap();
    let plugin = world.kernel.plugins().remove(0);
    assert_eq!(plugin.version, "3.0.0");
    assert!(plugin.folder.join("plugin.wasm").is_file());
    let world = world.again().await;
    world.up(ID).await;
    assert_eq!(world.kernel.plugins()[0].version, "3.0.0");
    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn an_update_reconciles_service_families_hooks_and_replacements_and_restores_the_choice() {
    let world = World::new();
    let other = "@b/echo";
    let old = r#"provides = ["echo/v1", "spare/v1", "same/v1"]
hooks = ["abc"]
points = [{ kind = "island.banner/v2", id = "hi", replaces = "@b/echo/hi", title = { zh = "甲", en = "A" } }]"#;
    let next = r#"provides = ["same/v2", "added/v1"]"#;
    world.fakes.script("old", || {
        plain(&["echo/v1", "spare/v1", "same/v1"], |_, _| Ok(()))
    });
    world.fakes.script("next", || plain(&["same/v2", "added/v1"], |_, _| Ok(())));
    world.install(other, "old", "provides = [\"echo/v1\", \"spare/v1\", \"same/v1\"]").await;
    world.install(ID, "old", old).await;
    world.up(ID).await;
    for key in ["echo", "spare", "same", "@b/echo/hi"] {
        world.kernel.choose(key, ID).unwrap();
    }
    let folder = world.package(ID, "2.0.0", "next", next);
    world.kernel.install(folder, true, Patience::User).await.unwrap();
    let world = world.again().await;
    world.up(ID).await;
    assert_eq!(world.kernel.holders("echo/v1"), [other]);
    assert_eq!(world.kernel.holder("echo/v1"), Holder::Vacant { was: ID.into() });
    assert!(world.kernel.choose("echo/v1", ID).is_err());
    assert!(world.call("echo/v1", "say", json!(1)).await.unwrap_err().is(Failure::NOT_READY));
    assert_eq!(world.kernel.holder("spare/v1"), Holder::Plugin(other.into()));
    assert_eq!(world.kernel.holders("same/v2"), [ID, other]);
    assert_eq!(world.kernel.holders("added/v1"), [ID]);
    assert!(world.kernel.holders("hooks/abc").is_empty());
    assert!(!world.kernel.holders("@b/echo/hi").iter().any(|name| name == ID));

    let before = world.kernel.snapshots(ID).remove(0);
    world.kernel.go_back_to(ID, &before.name).await.unwrap();
    let world = world.again().await;
    for key in ["echo", "spare", "same", "@b/echo/hi"] {
        assert_eq!(world.kernel.holders(key), [ID, other]);
        assert_eq!(world.kernel.holder(key), Holder::Plugin(ID.into()));
    }
    assert_eq!(world.kernel.holders("hooks/abc"), [ID]);
    assert_eq!(world.kernel.holder("added"), Holder::Nobody);
}
