mod fake;

use std::{sync::atomic::Ordering, time::Duration};

use app_kernel::{Ending, Kernel, Limits, News, Status, Why};
use fake::{World, lock, plain};
use fuyu_api::{Frame, Inbound, SignalKind, Surface};
use serde_json::{Value, json};
use tokio::time::Instant;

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

fn restless(own: &'static str, next: &'static str) -> impl Fn() -> fake::Act {
    move || {
        let serves: &'static [&'static str] = Box::leak(Box::new([own]));
        plain(serves, move |message, out| {
            if let Inbound::Call { id, method, .. } = message {
                out.done(*id, json!(null));
                if method == "go" {
                    out.call(next, "go", json!(null), None);
                }
            }
            Ok(())
        })
    }
}

async fn slowed(kernel: &Kernel, id: &str) -> bool {
    let plugins = kernel.plugins();
    plugins.iter().any(|now| &*now.id == id && now.slowed)
}

async fn pass(steps: usize) {
    for _ in 0..steps {
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        tokio::time::advance(Duration::from_millis(50)).await;
    }
}

#[tokio::test(start_paused = true)]
async fn plugins_that_only_call_themselves_or_each_other_are_slowed_down_too() {
    for (first, second) in [("one/v1", "one/v1"), ("one/v1", "two/v1")] {
        let world = World::with(Limits {
            often_for: Duration::from_secs(10),
            ..fake::quick()
        });
        world.fakes.script("one", restless("one/v1", second));
        world.fakes.script("two", restless("two/v1", first));
        world
            .install("@a/one", "one", "provides = [\"one/v1\"]")
            .await;
        world
            .install("@a/two", "two", "provides = [\"two/v1\"]")
            .await;
        world.call(first, "go", Value::Null).await.unwrap();
        for _ in 0..1_000 {
            if slowed(&world.kernel, "@a/one").await {
                break;
            }
            pass(1).await;
        }
        assert!(slowed(&world.kernel, "@a/one").await);
        pass(40).await;
        let before = world.heard("@a/one", "\"go\"");
        pass(40).await;
        let woken = world.heard("@a/one", "\"go\"") - before;
        assert!((1..=3).contains(&woken), "{woken} times in two seconds");

        let asked = Instant::now();
        world.call("one/v1", "hello", Value::Null).await.unwrap();
        assert!(asked.elapsed() < Duration::from_millis(100));
        world.kernel.turn_off("@a/one", Why::User).await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn questions_wait_in_a_queue_that_has_an_end() {
    let world = World::with(Limits {
        queued: 5,
        ..fake::quick()
    });
    world.fakes.script("mute", || Box::new(|_, _| Ok(())));
    let folder = world.package("@a/mute", "1.0.0", "mute", "");
    let installing = world
        .kernel
        .install(folder, false, app_kernel::Patience::User)
        .await;
    installing.unwrap();
    let frame = Frame {
        width: 1,
        height: 1,
        dark: false,
    };
    let asks = (0..8).map(|_| {
        let kernel = std::sync::Arc::clone(&world.kernel);
        tokio::spawn(async move { kernel.render("@a/mute", Surface::page("p"), frame).await })
    });
    let mut codes = Vec::new();
    for ask in asks.collect::<Vec<_>>() {
        codes.push(ask.await.unwrap().unwrap_err().code.to_string());
    }
    codes.sort();
    assert_eq!(codes[..3], ["busy", "busy", "busy"], "{codes:?}");
    assert_eq!(codes.iter().filter(|code| *code == "busy").count(), 3);
}

#[tokio::test(start_paused = true)]
async fn a_process_that_ends_before_the_plugin_is_up_is_not_started_again_at_once() {
    let world = World::new();
    let left = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(4));
    world.fakes.script("short", move || {
        let left = std::sync::Arc::clone(&left);
        plain(&[], move |message, _| {
            let ends = matches!(message, Inbound::Start(_))
                && left
                    .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| left.checked_sub(1))
                    .is_ok();
            if ends {
                return Err(Ending::ProcessLost {
                    running: false,
                    alone: false,
                });
            }
            Ok(())
        })
    });
    let began = Instant::now();
    world.install("@a/short", "short", "").await;
    world.up("@a/short").await;
    let took = began.elapsed();
    assert!(took >= Duration::from_millis(200 + 1_000 + 5_000 + 30_000), "{took:?}");
    assert_eq!(world.fakes.launches.load(Ordering::SeqCst), 5);

    let lost = Ending::ProcessLost {
        running: false,
        alone: false,
    };
    let began = Instant::now();
    world.fakes.end("@a/short", &lost);
    world
        .until(|world| world.fakes.launches.load(Ordering::SeqCst) == 6)
        .await;
    world.up("@a/short").await;
    assert!(began.elapsed() < Duration::from_millis(100));
}
