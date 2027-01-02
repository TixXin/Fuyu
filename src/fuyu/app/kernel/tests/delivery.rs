mod fake;

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use app_kernel::{Limits, Status};
use fake::{World, crash, lock, plain};
use fuyu_api::{Failure, Inbound, Out, Outbound, SignalKind, Surface, UserAct, raw, service};
use serde_json::{Value, json};

const READER: &str = "@a/reader";
const SERVICE: &str = "feed/v1";
const PROVIDES: &str = "provides = [\"feed/v1\"]";

async fn feed(world: &World) {
    world.fakes.script("feed", || {
        plain(&[SERVICE], |message, out| {
            if let Inbound::Call { id, method, body, .. } = message {
                let kind = if method == "state" { SignalKind::State } else { SignalKind::Event };
                for value in serde_json::from_str::<Vec<Value>>(body.get()).unwrap() {
                    out.publish(SERVICE, method, kind, value, Some(*id));
                }
                out.done(*id, Value::Null);
            }
            Ok(())
        })
    });
    world.install("@a/feed", "feed", PROVIDES).await;
    world.up("@a/feed").await;
}

async fn reader(world: &World, watches: usize, react: impl Fn(&Inbound) -> fake::Heard + Sync + Send + 'static) {
    let react = Arc::new(react);
    world.fakes.script("reader", move || {
        let react = Arc::clone(&react);
        plain(&[], move |message, out| {
            if let Inbound::Start(_) = message {
                for _ in 0..watches {
                    out.watch(SERVICE, "event", SignalKind::Event);
                    out.watch(SERVICE, "state", SignalKind::State);
                }
            }
            react(message)
        })
    });
    world.install(READER, "reader", "").await;
    world.up(READER).await;
}

#[tokio::test(start_paused = true)]
async fn a_bad_event_at_the_front_does_not_discard_an_unread_event_behind_it() {
    let world = World::new();
    feed(&world).await;
    reader(&world, 1, |message| match message {
        Inbound::Signal { body, .. } if body.get() == "11" => crash(),
        _ => Ok(()),
    }).await;
    world.call(SERVICE, "event", json!([11, 22])).await.unwrap();
    world.until(|w| w.heard(READER, "\"body\":22") == 1).await;
    assert_eq!(world.heard(READER, "\"body\":11"), 2);
    assert_eq!(world.kernel.status(READER), Some(Status::Running));
}

#[tokio::test(start_paused = true)]
async fn two_watches_of_the_same_event_do_not_use_up_its_retry_in_one_crash() {
    let world = World::new();
    feed(&world).await;
    let attempts = AtomicUsize::new(0);
    reader(&world, 2, move |message| {
        if matches!(message, Inbound::Signal { .. }) && attempts.fetch_add(1, Ordering::SeqCst) == 0 {
            return crash();
        }
        Ok(())
    }).await;
    world.call(SERVICE, "event", json!([7])).await.unwrap();
    world.until(|w| w.heard(READER, "\"body\":7") == 3).await;
    assert_eq!(world.heard(READER, "\"watch\":1,"), 2);
    assert_eq!(world.heard(READER, "\"watch\":3,"), 1);
}

#[tokio::test(start_paused = true)]
async fn a_second_copy_of_a_poisoned_event_cannot_trigger_a_third_crash() {
    let world = World::new();
    feed(&world).await;
    reader(&world, 2, |message| match message {
        Inbound::Signal { body, .. } if body.get() == "11" => crash(),
        _ => Ok(()),
    }).await;
    world.call(SERVICE, "event", json!([11, 22])).await.unwrap();
    world.until(|w| w.heard(READER, "\"body\":22") == 2).await;
    assert_eq!(world.heard(READER, "\"body\":11"), 2);
    assert_eq!(world.heard(READER, "\"from\":1,\"to\":1"), 2);
    assert_eq!(world.kernel.status(READER), Some(Status::Running));
}

#[tokio::test(start_paused = true)]
async fn both_watches_receive_a_large_event_and_a_large_state_in_separate_turns() {
    let world = World::new();
    feed(&world).await;
    reader(&world, 2, |_| Ok(())).await;
    for method in ["event", "state"] {
        let large = format!("{method}-{}", "x".repeat(2 << 20));
        world.call(SERVICE, method, json!([large])).await.unwrap();
        let mark = format!("\"body\":\"{method}-");
        world.until(|w| w.heard(READER, &mark) == 2).await;
    }
    for watch in 1..=4 {
        assert_eq!(world.heard(READER, &format!("\"watch\":{watch},")), 1);
    }
}

service! {
    pub trait Bells as BellsV1 = "bells/v1" {
        event rang -> u32;
    }
}

struct BellsSource;
impl Bells for BellsSource {}

#[tokio::test(start_paused = true)]
async fn a_source_that_fails_or_finishes_reconnects_without_a_new_watch() {
    let world = World::new();
    let attempts = Arc::new(AtomicUsize::new(0));
    let started = Arc::clone(&attempts);
    world.kernel.system("bells", |_| {}, move |ctx| {
        ctx.provide::<BellsV1>(Arc::new(BellsSource)).event(BellsV1::rang(), move |_, (), out| {
            let attempt = started.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move {
                match attempt {
                    0 => Err(Failure::new("offline", "disconnected")),
                    1 => Ok(()),
                    _ => {
                        out.send(&91)?;
                        std::future::pending().await
                    }
                }
            })
        });
        Ok(())
    }).unwrap();
    world.fakes.script("reader", || plain(&[], |message, out| {
        if let Inbound::Start(_) = message {
            out.watch("bells/v1", "rang", SignalKind::Event);
        }
        Ok(())
    }));
    world.install(READER, "reader", "").await;
    world.until(|w| w.heard(READER, "\"body\":91") == 1).await;
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
    assert_eq!(world.heard(READER, "\"watch-failed\""), 1);
    assert_eq!(world.heard(READER, "\"retrying\":true"), 1);
    assert_eq!(world.heard(READER, "\"start\""), 1);
}

#[tokio::test(start_paused = true)]
async fn a_source_that_answers_not_found_or_gone_stops_without_retrying() {
    for code in [Failure::NOT_FOUND, "gone"] {
        let world = World::new();
        let attempts = Arc::new(AtomicUsize::new(0));
        let started = Arc::clone(&attempts);
        world.kernel.system("bells", |_| {}, move |ctx| {
            ctx.provide::<BellsV1>(Arc::new(BellsSource)).event(BellsV1::rang(), move |_, (), _| {
                started.fetch_add(1, Ordering::SeqCst);
                Box::pin(async move { Err(Failure::new(code, "no longer exists")) })
            });
            Ok(())
        }).unwrap();
        world.fakes.script("reader", || plain(&[], |message, out| {
            if let Inbound::Start(_) = message {
                out.watch("bells/v1", "rang", SignalKind::Event);
            }
            Ok(())
        }));
        world.install(READER, "reader", "").await;
        world.until(|w| w.heard(READER, "\"retrying\":false") == 1).await;
        tokio::time::advance(tokio::time::Duration::from_secs(60)).await;
        tokio::task::yield_now().await;
        assert_eq!(attempts.load(Ordering::SeqCst), 1, "{code}");
        assert_eq!(world.heard(READER, "\"watch-failed\""), 1, "{code}");
        assert_eq!(world.heard(READER, "\"retrying\":true"), 0, "{code}");
        world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn an_important_event_is_confirmed_only_after_both_copies_finish() {
    let world = World::new();
    let confirms = Arc::new(AtomicUsize::new(0));
    let done = Arc::clone(&confirms);
    world.kernel.system("bells", |_| {}, move |ctx| {
        ctx.provide::<BellsV1>(Arc::new(BellsSource)).own(BellsV1::rang(), move |_, (), out| {
            let done = Arc::clone(&done);
            Box::pin(async move {
                out.send_confirmed(&77, Arc::new(move || {
                    done.fetch_add(1, Ordering::SeqCst);
                }))?;
                std::future::pending().await
            })
        });
        Ok(())
    }).unwrap();
    let seen = Arc::new(AtomicUsize::new(0));
    let checks = Arc::clone(&confirms);
    world.fakes.script("reader", move || {
        let (seen, checks) = (Arc::clone(&seen), Arc::clone(&checks));
        plain(&[], move |message, out| {
            match message {
                Inbound::Start(_) => {
                    out.watch("bells/v1", "rang", SignalKind::Event);
                    out.watch("bells/v1", "rang", SignalKind::Event);
                }
                Inbound::Signal { .. } => {
                    assert_eq!(checks.load(Ordering::SeqCst), 0);
                    if seen.fetch_add(1, Ordering::SeqCst) == 0 {
                        return crash();
                    }
                }
                _ => {}
            }
            Ok(())
        })
    });
    world.install(READER, "reader", "").await;
    world.until(|_| confirms.load(Ordering::SeqCst) == 1).await;
    assert_eq!(world.heard(READER, "\"body\":77"), 3);
}

#[tokio::test(start_paused = true)]
async fn a_retired_source_cannot_send_to_the_same_watch_number_reused_on_the_same_topic() {
    let world = World::new();
    let sources: Arc<Mutex<Vec<Out<u32>>>> = Arc::default();
    let outs = Arc::clone(&sources);
    world.kernel.system("bells", |_| {}, move |ctx| {
        ctx.provide::<BellsV1>(Arc::new(BellsSource)).event(BellsV1::rang(), move |_, (), out| {
            lock(&outs).push(out);
            Box::pin(std::future::pending())
        });
        Ok(())
    }).unwrap();
    world.fakes.script("reader", || plain(&[], |message, out| {
        if matches!(message, Inbound::Start(_) | Inbound::Act { .. }) {
            out.said.push(Outbound::Watch {
                id: 7, service: "bells/v1".into(), signal: "rang".into(),
                kind: SignalKind::Event, body: raw(&()).unwrap(),
            });
        }
        Ok(())
    }));
    world.install(READER, "reader", "").await;
    world.until(|_| lock(&sources).len() == 1).await;
    world.kernel.act(READER, Surface::page("p"), UserAct::default());
    world.until(|_| lock(&sources).len() == 2).await;
    lock(&sources)[0].send(&100).unwrap();
    lock(&sources)[1].send(&200).unwrap();
    world.until(|w| w.heard(READER, "\"body\":200") == 1).await;
    assert_eq!(world.heard(READER, "\"body\":100"), 0);
}

#[tokio::test(start_paused = true)]
async fn published_events_and_cached_states_use_the_same_parameters_as_the_watch() {
    let world = World::new();
    world.fakes.script("feed", || plain(&[SERVICE], |message, out| {
        let kind = match message {
            Inbound::Start(_) => "state",
            Inbound::Call { id, .. } => {
                out.done(*id, Value::Null);
                "event"
            }
            _ => return Ok(()),
        };
        for n in [1, 2] {
            let text = format!(r#"{{"publish":{{"service":"feed/v1","signal":"{kind}","kind":"{kind}","param":{{"z":0,"id":{n}}},"body":{n}}}}}"#);
            out.said.push(serde_json::from_str(&text).unwrap());
        }
        Ok(())
    }));
    world.install("@a/feed", "feed", PROVIDES).await;
    world.up("@a/feed").await;
    world.fakes.script("reader", || plain(&[], |message, out| {
        if let Inbound::Start(_) = message {
            for (signal, kind) in [("state", SignalKind::State), ("event", SignalKind::Event)] {
                for n in [1, 2] {
                    let id = out.number();
                    out.said.push(Outbound::Watch {
                        id, service: SERVICE.into(), signal: signal.into(), kind,
                        body: raw(&json!({"id":n, "z":0})).unwrap(),
                    });
                }
            }
        }
        Ok(())
    }));
    world.install(READER, "reader", "").await;
    world.up(READER).await;
    world.call(SERVICE, "event", Value::Null).await.unwrap();
    world.until(|w| w.heard(READER, "\"signal\"") >= 4).await;
    let mut heard: Vec<_> = lock(&world.fakes.heard).iter()
        .filter(|(plugin, _)| &**plugin == READER)
        .filter_map(|(_, text)| match serde_json::from_str::<Inbound>(text).unwrap() {
            Inbound::Signal { watch, body, .. } => Some((watch, body.get().to_owned())),
            _ => None,
        }).collect();
    heard.sort();
    assert_eq!(heard, [(1, "1"), (2, "2"), (3, "1"), (4, "2")].map(|(id, s)| (id, s.to_owned())));
}

#[tokio::test(start_paused = true)]
async fn an_explicit_delta_cannot_overwrite_an_older_full_state_without_a_flag() {
    let world = World::new();
    world.fakes.script("feed", || plain(&[SERVICE], |message, out| {
        if let Inbound::Start(_) = message {
            for text in [
                r#"{"publish":{"service":"feed/v1","signal":"state","kind":"state","body":[1,2]}}"#,
                r#"{"publish":{"service":"feed/v1","signal":"state","kind":"state","full":false,"body":[3]}}"#,
            ] {
                out.said.push(serde_json::from_str(text).unwrap());
            }
        }
        Ok(())
    }));
    world.install("@a/feed", "feed", PROVIDES).await;
    world.up("@a/feed").await;
    reader(&world, 1, |_| Ok(())).await;
    world.until(|w| w.heard(READER, "\"signal\"") == 1).await;
    assert_eq!(world.heard(READER, "\"body\":[1,2]"), 1);
    assert_eq!(world.heard(READER, "\"body\":[3]"), 0);
}

#[tokio::test(start_paused = true)]
async fn eviction_reports_exactly_the_missing_range_even_if_nothing_fits() {
    for (events, event_bytes, last) in [(1, 100, 2), (10, 2, 2), (10, 1, 3)] {
        let world = World::with(Limits { events, event_bytes, ..fake::quick() });
        feed(&world).await;
        reader(&world, 1, |_| Ok(())).await;
        world.call(SERVICE, "event", json!([11, 22, 33])).await.unwrap();
        world.until(|w| w.heard(READER, "\"gap\"") == 1).await;
        assert_eq!(world.heard(READER, &format!("\"watch\":1,\"from\":1,\"to\":{last}")), 1);
        if last == 2 {
            world.until(|w| w.heard(READER, "\"body\":33") == 1).await;
        }
        assert_eq!(world.heard(READER, "\"body\":11"), 0);
        assert_eq!(world.heard(READER, "\"body\":22"), 0);
    }
}
