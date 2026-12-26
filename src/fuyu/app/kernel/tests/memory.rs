mod fake;

use app_kernel::{About, Limits, Patience, Status, Why};
use fake::{World, crash, files_below, lock, plain};
use fuyu_api::{Inbound, Outbound, raw};
use serde_json::{Value, json};

const MARK: &str = "marked-words-7f3a";
const HOLDS: &str = "provides = [\"hold/v1\"]";

fn holder() -> fake::Act {
    let mut held = Value::Null;
    plain(&["hold/v1"], move |message, out| {
        match message {
            Inbound::Start(start) => {
                if let Some(memory) = &start.memory {
                    held = serde_json::from_str(memory.get()).unwrap();
                }
            }
            Inbound::Call {
                id, method, body, ..
            } => match method.as_str() {
                "hold" => {
                    out.said.push(Outbound::Memory { body: body.clone() });
                    out.done(*id, json!(null));
                }
                "hoard" => {
                    let body = raw(&"x".repeat(1 << 20)).unwrap();
                    out.said.push(Outbound::Memory { body });
                    out.done(*id, json!(null));
                }
                "save" => {
                    out.keep(serde_json::from_str(body.get()).unwrap());
                    out.done(*id, json!(null));
                }
                "crash" => return crash(),
                _ => out.done(*id, held.clone()),
            },
            _ => {}
        }
        Ok(())
    })
}

async fn world() -> World {
    let world = World::new();
    world.fakes.script("hold", holder);
    world.install("@a/hold", "hold", HOLDS).await;
    world
}

async fn held(world: &World) -> Value {
    world.call("hold/v1", "held", json!(null)).await.unwrap()
}

async fn hold(world: &World, what: Value) {
    world.call("hold/v1", "hold", what).await.unwrap();
}

async fn idle(world: &World) {
    world
        .until(|world| world.kernel.status("@a/hold") == Some(Status::Idle))
        .await;
}

fn is_written(world: &World) -> bool {
    files_below(world.home.path()).iter().any(|path| {
        let bytes = std::fs::read(path).unwrap();
        bytes
            .windows(MARK.len())
            .any(|part| part == MARK.as_bytes())
    })
}

#[tokio::test(start_paused = true)]
async fn what_is_kept_in_memory_comes_back_until_fuyu_ends() {
    let world = world().await;
    assert_eq!(held(&world).await, json!(null));
    hold(&world, json!(MARK)).await;
    idle(&world).await;
    assert_eq!(held(&world).await, json!(MARK));
    assert!(world.call("hold/v1", "crash", json!(null)).await.is_err());
    assert_eq!(held(&world).await, json!(MARK));
    let world = world.again().await;
    assert_eq!(held(&world).await, json!(null));
}

#[tokio::test(start_paused = true)]
async fn it_is_gone_when_the_plugin_lets_go_or_is_turned_off_or_removed() {
    let world = world().await;
    hold(&world, json!(MARK)).await;
    hold(&world, json!(null)).await;
    idle(&world).await;
    assert_eq!(held(&world).await, json!(null));

    hold(&world, json!(MARK)).await;
    world.kernel.turn_off("@a/hold", Why::User).await.unwrap();
    world.kernel.turn_on("@a/hold").await.unwrap();
    assert_eq!(held(&world).await, json!(null));

    hold(&world, json!(MARK)).await;
    world.kernel.uninstall("@a/hold", false).await.unwrap();
    world.install("@a/hold", "hold", HOLDS).await;
    assert_eq!(held(&world).await, json!(null));
}

#[tokio::test(start_paused = true)]
async fn an_update_keeps_it_and_another_source_does_not_get_it() {
    let world = world().await;
    let put = async |version: &str, official: bool| {
        let folder = world.package("@a/hold", version, "hold", HOLDS);
        let done = world.kernel.install(folder, official, Patience::User).await;
        done.unwrap();
    };
    put("1.1.0", true).await;
    hold(&world, json!(MARK)).await;
    put("1.2.0", true).await;
    assert_eq!(held(&world).await, json!(MARK));

    world.fakes.script("bad", || plain(&[], |_, _| crash()));
    let bad = world.package("@a/hold", "1.3.0", "bad", HOLDS);
    let refused = world.kernel.install(bad, false, Patience::User).await;
    assert!(refused.is_err());
    assert_eq!(held(&world).await, json!(MARK));

    put("1.4.0", false).await;
    assert_eq!(held(&world).await, json!(null));
}

#[tokio::test(start_paused = true)]
async fn it_is_found_in_no_file_no_news_and_no_report() {
    let world = world().await;
    world.kernel.record(true);
    hold(&world, json!({ "text": MARK })).await;
    world.kernel.log("@a/hold").await;
    assert!(!is_written(&world), "while it runs");
    idle(&world).await;
    assert_eq!(held(&world).await["text"], json!(MARK));
    let folder = world.package("@a/hold", "1.1.0", "hold", HOLDS);
    world
        .kernel
        .install(folder, false, Patience::User)
        .await
        .unwrap();
    assert!(!world.kernel.snapshots("@a/hold").is_empty());
    assert!(!is_written(&world), "in the copy made before an update");
    hold(&world, json!({ "text": MARK })).await;
    for _ in 0..3 {
        assert!(world.call("hold/v1", "crash", json!(null)).await.is_err());
        world.kernel.log("@a/hold").await;
        assert!(!is_written(&world), "after a crash");
    }
    let about = About {
        version: "1.0.0",
        logs: &[],
        touched: false,
    };
    assert!(!world.kernel.diagnostics(about).await.contains(MARK));
    assert!(!world.trouble(MARK));
    world.kernel.close().await;
    assert!(!is_written(&world), "after the end");
}

#[tokio::test(start_paused = true)]
async fn too_much_is_refused_and_the_one_before_is_kept() {
    let world = world().await;
    hold(&world, json!(MARK)).await;
    world.call("hold/v1", "hoard", json!(null)).await.unwrap();
    world.until(|world| world.trouble("was not taken")).await;
    idle(&world).await;
    assert_eq!(held(&world).await, json!(MARK));

    let world = World::with(Limits {
        state_bytes: 8,
        ..fake::quick()
    });
    world.fakes.script("hold", holder);
    world.install("@a/hold", "hold", HOLDS).await;
    hold(&world, json!("123456")).await;
    hold(&world, json!("1234567")).await;
    world.until(|world| world.trouble("was not taken")).await;
    idle(&world).await;
    assert_eq!(held(&world).await, json!("123456"));
}

#[tokio::test(start_paused = true)]
async fn a_state_that_is_not_written_is_told_once_and_once_more_when_it_is() {
    let world = world().await;
    let save = async |what: Value| {
        world.call("hold/v1", "save", what).await.unwrap();
        world.kernel.log("@a/hold").await;
        world.kernel.log("@a/hold").await;
    };
    let told =
        |saved: bool| world.heard("@a/hold", &format!("{{\"saved\":{{\"saved\":{saved}}}}}"));
    save(json!(1)).await;
    assert_eq!((told(false), told(true)), (0, 0));

    let path = world.inside("kept/@a/hold/state.json");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    save(json!(2)).await;
    save(json!(3)).await;
    world.until(|_| told(false) == 1).await;
    idle(&world).await;
    held(&world).await;
    world.until(|_| told(false) == 2).await;
    assert_eq!(told(true), 0);

    std::fs::remove_dir(&path).unwrap();
    save(json!(4)).await;
    world.until(|_| told(true) == 1).await;
    assert_eq!(std::fs::read(&path).unwrap(), b"4");

    save(json!("x".repeat(1 << 20))).await;
    world.until(|_| told(false) == 3).await;
    save(json!(5)).await;
    world.until(|_| told(true) == 2).await;
    assert!(
        lock(&world.news)
            .iter()
            .all(|news| !format!("{news:?}").contains("xxxx"))
    );
}
