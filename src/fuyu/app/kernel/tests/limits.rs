mod fake;

use std::time::Duration;

use app_kernel::{Ending, News, Status, Why};
use fake::{World, lock, plain};
use fuyu_api::{Inbound, SignalKind};
use serde_json::json;

const HOARD: &str = "provides = [\"hoard/v1\"]";

fn hoard() -> fake::Act {
    plain(&["hoard/v1"], |message, out| {
        if let Inbound::Call {
            id, method, body, ..
        } = message
        {
            let size: usize = serde_json::from_str(body.get()).unwrap();
            let body = json!(format!("{method}:{}", "x".repeat(size)));
            out.publish("hoard/v1", method, SignalKind::State, body, None);
            out.done(*id, json!(null));
        }
        Ok(())
    })
}

async fn world() -> World {
    let world = World::new();
    world.fakes.script("hoard", hoard);
    world.install("@a/hoard", "hoard", HOARD).await;
    world
}

async fn put(world: &World, signal: &str, size: usize) {
    world
        .call("hoard/v1", signal, json!(size))
        .await
        .unwrap();
}

fn troubles(world: &World, part: &str) -> Vec<String> {
    let news = lock(&world.news);
    let told = news.iter().filter_map(|news| match news {
        News::Trouble { plugin, detail } => Some(format!("{plugin:?} {detail}")),
        _ => None,
    });
    told.filter(|line| line.contains(part)).collect()
}

async fn given(world: &World, id: &str, signals: &'static [&'static str]) -> Vec<usize> {
    let script = format!("reader{id}");
    world.fakes.script(&script, move || {
        plain(&[], move |message, out| {
            if let Inbound::Start(_) = message {
                for signal in signals {
                    out.watch("hoard/v1", signal, SignalKind::State);
                }
            }
            Ok(())
        })
    });
    let id = format!("@a/{id}");
    world.install(&id, &script, "").await;
    world.up(&id).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let news = lock(&world.fakes.heard);
    let sizes = signals.iter().map(|signal| {
        let of = news.iter().filter(|(plugin, _)| **plugin == *id);
        let mut texts = of.filter_map(|(_, text)| text.split_once(&format!("\"{signal}:")));
        texts.next_back().map_or(0, |(_, rest)| rest.find('"').unwrap())
    });
    sizes.collect()
}

#[tokio::test(start_paused = true)]
async fn a_plugin_leaves_at_most_64_states() {
    let world = world().await;
    for number in 0..70 {
        put(&world, &format!("s{number}"), 1).await;
    }
    put(&world, "s0", 2).await;
    let told = troubles(&world, "at most 64 states");
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("@a/hoard") && told[0].contains("hoard/v1 s64"));
    let first = given(&world, "one", &["s0", "s63", "s64", "s69"]).await;
    assert_eq!(first, [2, 1, 0, 0]);
    assert_eq!(world.kernel.status("@a/hoard"), Some(Status::Running));

    let lost = Ending::ProcessLost {
        running: false,
        alone: false,
    };
    world.fakes.end("@a/hoard", &lost);
    world.up("@a/hoard").await;
    put(&world, "s64", 1).await;
    assert_eq!(given(&world, "two", &["s0", "s64"]).await, [2, 0]);

    world.kernel.turn_off("@a/hoard", Why::User).await.unwrap();
    world.kernel.turn_on("@a/hoard").await.unwrap();
    world.up("@a/hoard").await;
    put(&world, "s64", 1).await;
    assert_eq!(given(&world, "three", &["s0", "s64"]).await, [0, 1]);
}

#[tokio::test(start_paused = true)]
async fn the_states_a_plugin_leaves_hold_16_megabytes_together() {
    let world = world().await;
    const PART: usize = 3_600_000;
    for signal in ["a", "b", "c", "d", "e", "f"] {
        put(&world, signal, PART).await;
    }
    let told = troubles(&world, "16777216");
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("hoard/v1 e") && told[0].contains("3600004"));
    put(&world, "a", 5).await;
    put(&world, "e", PART).await;
    put(&world, "a", PART).await;
    assert_eq!(troubles(&world, "16777216").len(), 2);
    let kept = given(&world, "one", &["a", "e", "f"]).await;
    assert_eq!(kept, [5, PART, 0]);
}

#[tokio::test(start_paused = true)]
async fn a_signal_with_an_endless_name_is_not_taken() {
    let world = world().await;
    let (long, fits) = ("n".repeat(65), "n".repeat(64));
    put(&world, &long, 1).await;
    put(&world, &fits, 1).await;
    let told = troubles(&world, "64 bytes");
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(!told[0].contains(&long));
}
