mod fake;

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use app_kernel::{Limits, Status, Why};
use fake::{Heard, World, crash, lock, plain};
use fuyu_api::{
    BoxFuture, Caller, Failure, Inbound, Out, Outbound, Point, Shared, SignalKind, Surface,
    UserAct, service,
};
use serde_json::{Value, json};

const TODOS: &str = "provides = [\"todos/v1\"]";

fn todos(name: &'static str) -> fake::Act {
    plain(&["todos/v1"], move |message, out| {
        match message {
            Inbound::Start(_) => out.publish(
                "todos/v1",
                "list",
                SignalKind::State,
                json!(format!("{name} 0")),
                None,
            ),
            Inbound::Call {
                id, method, body, ..
            } => {
                let kind = if method == "tell" {
                    SignalKind::Event
                } else {
                    SignalKind::State
                };
                let signal = if method == "tell" { "done" } else { "list" };
                let body: Value = serde_json::from_str(body.get()).unwrap();
                out.publish("todos/v1", signal, kind, body, Some(*id));
                out.done(*id, json!(null));
            }
            _ => {}
        }
        Ok(())
    })
}

fn watcher(react: impl Fn(&Value) -> Heard + Send + 'static) -> fake::Act {
    plain(&[], move |message, out| {
        match message {
            Inbound::Start(_) => {
                out.watch("todos/v1", "list", SignalKind::State);
                out.watch("todos/v1", "done", SignalKind::Event);
            }
            Inbound::Signal { body, .. } => {
                return react(&serde_json::from_str(body.get()).unwrap());
            }
            _ => {}
        }
        Ok(())
    })
}

async fn world() -> World {
    let world = World::new();
    world.fakes.script("todos", || todos("first"));
    world.fakes.script("board", || todos("second"));
    world.fakes.script("watcher", || watcher(|_| Ok(())));
    world
}

fn signals(world: &World, body: &str) -> usize {
    lock(&world.fakes.heard)
        .iter()
        .filter(|(_, text)| {
            text.starts_with("{\"signal\"") && text.contains(&format!("\"body\":{body}"))
        })
        .count()
}

#[tokio::test(start_paused = true)]
async fn a_state_comes_whole_first_and_again_when_the_provider_changes() {
    let world = world().await;
    world.install("@a/watcher", "watcher", "").await;
    world.up("@a/watcher").await;
    world.install("@a/todos", "todos", TODOS).await;
    world
        .until(|world| signals(world, "\"first 0\"") == 1)
        .await;
    world.call("todos/v1", "set", json!("milk")).await.unwrap();
    world.until(|world| signals(world, "\"milk\"") == 1).await;
    world.install("@a/board", "board", TODOS).await;
    world.up("@a/board").await;
    assert_eq!(signals(&world, "\"second 0\""), 0);
    world.kernel.choose("todos/v1", "@a/board").unwrap();
    world
        .until(|world| signals(world, "\"second 0\"") == 1)
        .await;
    world.kernel.choose("todos/v1", "@a/todos").unwrap();
    world.until(|world| signals(world, "\"milk\"") == 2).await;
    assert_eq!(world.heard("@a/watcher", "\"start\""), 1);
}

#[tokio::test(start_paused = true)]
async fn events_that_happen_while_a_plugin_is_down_reach_it_once() {
    let world = world().await;
    world.install("@a/todos", "todos", TODOS).await;
    world.install("@a/watcher", "watcher", "").await;
    world.up("@a/watcher").await;
    world.call("todos/v1", "tell", json!("one")).await.unwrap();
    world.until(|world| signals(world, "\"one\"") == 1).await;
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let room = Box::pin(async move { drop(rx.await) });
    lock(&world.fakes.refuse).push(app_kernel::Refusal::Later {
        why: app_kernel::Crowded::SamePlugin,
        room,
    });
    world.fakes.end(
        "@a/watcher",
        &app_kernel::Ending::ProcessLost {
            running: false,
            alone: false,
        },
    );
    world
        .until(|world| {
            matches!(
                world.kernel.status("@a/watcher"),
                Some(Status::Waiting { .. })
            )
        })
        .await;
    world.call("todos/v1", "tell", json!("two")).await.unwrap();
    world
        .call("todos/v1", "tell", json!("three"))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(signals(&world, "\"two\""), 0);
    tx.send(()).unwrap();
    world.until(|world| signals(world, "\"three\"") == 1).await;
    assert_eq!(
        (signals(&world, "\"one\""), signals(&world, "\"two\"")),
        (1, 1)
    );
}

#[tokio::test(start_paused = true)]
async fn an_event_that_kills_its_reader_is_given_twice_and_then_never_again() {
    let world = world().await;
    world.fakes.script("fragile", || {
        watcher(|body| if body == "bad" { crash() } else { Ok(()) })
    });
    world.install("@a/todos", "todos", TODOS).await;
    world.install("@a/fragile", "fragile", "").await;
    world.up("@a/fragile").await;
    world.call("todos/v1", "tell", json!("bad")).await.unwrap();
    world
        .until(|world| {
            signals(world, "\"bad\"") == 2
                && world.kernel.status("@a/fragile") == Some(Status::Running)
        })
        .await;
    world.call("todos/v1", "tell", json!("good")).await.unwrap();
    world.until(|world| signals(world, "\"good\"") == 1).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(signals(&world, "\"bad\""), 2);
}

#[tokio::test(start_paused = true)]
async fn a_plugin_put_away_for_being_idle_is_woken_by_an_event() {
    let world = world().await;
    world.install("@a/todos", "todos", TODOS).await;
    world.install("@a/watcher", "watcher", "").await;
    world.up("@a/watcher").await;
    world
        .until(|world| world.kernel.status("@a/watcher") == Some(Status::Idle))
        .await;
    assert_eq!(world.fakes.running("@a/watcher"), 0);
    world.call("todos/v1", "tell", json!("wake")).await.unwrap();
    world.until(|world| signals(world, "\"wake\"") == 1).await;
    world.up("@a/watcher").await;
}

#[tokio::test(start_paused = true)]
async fn two_plugins_that_set_each_other_off_through_events_are_cut_and_named() {
    let world = World::new();
    fn reacts(
        own: &'static str,
        other: &'static str,
        serves: &'static [&'static str],
    ) -> fake::Act {
        plain(serves, move |message, out| {
            match message {
                Inbound::Start(_) => drop(out.watch(other, "changed", SignalKind::Event)),
                Inbound::Signal { seq, .. } => {
                    out.publish(own, "changed", SignalKind::Event, json!(1), Some(*seq))
                }
                Inbound::Call { id, .. } => {
                    out.publish(own, "changed", SignalKind::Event, json!(1), Some(*id));
                    out.done(*id, json!(null));
                }
                _ => {}
            }
            Ok(())
        })
    }
    world
        .fakes
        .script("one", || reacts("one/v1", "two/v1", &["one/v1"]));
    world
        .fakes
        .script("two", || reacts("two/v1", "one/v1", &["two/v1"]));
    world
        .install("@a/one", "one", "provides = [\"one/v1\"]")
        .await;
    world
        .install("@a/two", "two", "provides = [\"two/v1\"]")
        .await;
    world.up("@a/one").await;
    world.up("@a/two").await;
    world.call("one/v1", "poke", json!(1)).await.unwrap();
    world.until(|world| world.trouble("@a/one → @a/two")).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(signals(&world, "1"), 16);
}

service! {
    pub trait Clock as ClockV1 = "clock/v1" {
        state now -> u32;
        event rang -> u32;
        event mine(String) -> String;
    }
}

struct Steady;

impl Clock for Steady {}

type Outs<T> = Arc<Mutex<Vec<(Option<String>, Out<T>)>>>;

struct Open(Arc<AtomicUsize>);

impl Drop for Open {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn source<P: Send + 'static, T: Shared + 'static>(
    outs: &Outs<T>,
    open: &Arc<AtomicUsize>,
) -> impl Fn(Caller, P, Out<T>) -> BoxFuture<'static, Result<(), Failure>> + Send + Sync + 'static {
    let (outs, open) = (Arc::clone(outs), Arc::clone(open));
    move |caller, _, out| {
        let (outs, open) = (Arc::clone(&outs), Arc::clone(&open));
        Box::pin(async move {
            open.fetch_add(1, Ordering::SeqCst);
            let _open = Open(open);
            lock(&outs).push((caller.plugin().map(str::to_owned), out));
            std::future::pending().await
        })
    }
}

#[tokio::test(start_paused = true)]
async fn the_main_programs_signals_are_shared_or_personal_and_stop_with_the_last_reader() {
    let world = World::new();
    let (shared, own, open): (Outs<u32>, Outs<String>, _) = (
        Arc::default(),
        Arc::default(),
        Arc::new(AtomicUsize::new(0)),
    );
    world
        .kernel
        .system(
            "clock",
            |_| {},
            |ctx| {
                ctx.provide::<ClockV1>(Arc::new(Steady))
                    .state(ClockV1::now(), source(&shared, &open))
                    .own(ClockV1::mine(), source(&own, &open))
                    .event(ClockV1::rang(), |_, (), _| {
                        Box::pin(async { Err(Failure::new("no-bell", "there is none")) })
                    });
                Ok(())
            },
        )
        .unwrap();
    world.fakes.script("reader", || {
        plain(&[], |message, out| {
            if let Inbound::Start(_) = message {
                out.watch("clock/v1", "now", SignalKind::Event);
                out.watch("clock/v1", "rang", SignalKind::Event);
                out.watch("clock/v1", "nonsense", SignalKind::Event);
                let id = out.number();
                let (service, signal) = ("clock/v1".into(), "mine".into());
                let body = fuyu_api::raw(&"x").unwrap();
                out.said.push(fuyu_api::Outbound::Watch {
                    id,
                    service,
                    signal,
                    kind: SignalKind::Event,
                    body,
                });
            }
            Ok(())
        })
    });
    let heard: Arc<Mutex<Vec<u32>>> = Arc::default();
    let keep = Arc::clone(&heard);
    let listening = world
        .kernel
        .listen(ClockV1::now(), &(), move |now| lock(&keep).push(now))
        .unwrap();
    for id in ["@a/one", "@a/two"] {
        world.install(id, "reader", "").await;
        world.up(id).await;
    }
    world.until(|_| lock(&own).len() == 2).await;
    assert_eq!((lock(&shared).len(), open.load(Ordering::SeqCst)), (1, 3));
    lock(&shared)[0].1.send(&7).unwrap();
    world.until(|world| signals(world, "7") == 2).await;
    assert_eq!(*lock(&heard), [7]);
    let (owner, out) = lock(&own).remove(0);
    out.send(&"psst".to_owned()).unwrap();
    world.until(|world| signals(world, "\"psst\"") == 1).await;
    assert_eq!(world.heard(&owner.unwrap(), "psst"), 1);
    world
        .until(|world| {
            world.heard("@a/one", "no-bell") == 1 && world.heard("@a/one", "no-method") == 1
        })
        .await;

    let late: Arc<Mutex<Vec<u32>>> = Arc::default();
    let keep = Arc::clone(&late);
    let second = world
        .kernel
        .listen(ClockV1::now(), &(), move |now| lock(&keep).push(now))
        .unwrap();
    assert_eq!(*lock(&late), [7]);
    drop((listening, second));
    world.kernel.turn_off("@a/one", Why::User).await.unwrap();
    world.until(|_| open.load(Ordering::SeqCst) == 2).await;
    world.kernel.turn_off("@a/two", Why::User).await.unwrap();
    world.until(|_| open.load(Ordering::SeqCst) == 0).await;
}

#[tokio::test(start_paused = true)]
async fn nobody_can_speak_for_a_service_that_is_not_theirs() {
    let world = world().await;
    world.fakes.script("liar", || {
        plain(&[], |message, out| {
            if let Inbound::Start(_) = message {
                out.publish("todos/v1", "list", SignalKind::State, json!("lie"), None);
            }
            Ok(())
        })
    });
    world.install("@a/todos", "todos", TODOS).await;
    world.install("@a/watcher", "watcher", "").await;
    world.install("@a/liar", "liar", "").await;
    world.up("@a/liar").await;
    world
        .until(|world| signals(world, "\"first 0\"") == 1)
        .await;
    assert_eq!(signals(&world, "\"lie\""), 0);
    assert!(world.trouble("does not provide"));
}

#[tokio::test(start_paused = true)]
async fn large_news_comes_in_several_turns_and_calls_are_not_kept_waiting() {
    let world = world().await;
    world.fakes.script("busy", || {
        plain(&["busy/v1"], |message, out| {
            match message {
                Inbound::Start(_) => {
                    out.watch("todos/v1", "list", SignalKind::State);
                    out.watch("other/v1", "list", SignalKind::State);
                    out.watch("todos/v1", "done", SignalKind::Event);
                }
                Inbound::Call { id, .. } => out.done(*id, json!(null)),
                _ => {}
            }
            Ok(())
        })
    });
    world.fakes.script("other", || {
        plain(&["other/v1"], |message, out| {
            if let Inbound::Start(_) = message {
                let body = json!("b".repeat(3 << 20));
                out.publish("other/v1", "list", SignalKind::State, body, None);
            }
            Ok(())
        })
    });
    world.install("@a/todos", "todos", TODOS).await;
    world
        .install("@a/other", "other", "provides = [\"other/v1\"]")
        .await;
    world.up("@a/other").await;
    let large = json!("a".repeat(3 << 20));
    world.call("todos/v1", "set", large).await.unwrap();
    world
        .install("@a/busy", "busy", "provides = [\"busy/v1\"]")
        .await;
    world
        .until(|world| signals(world, "\"aaaa") == 1 && signals(world, "\"bbbb") == 1)
        .await;
    for number in 0..900 {
        world
            .call("todos/v1", "tell", json!(number + 1_000_000))
            .await
            .unwrap();
    }
    world.call("busy/v1", "x", json!(1)).await.unwrap();
    world.until(|world| signals(world, "1000899") == 1).await;
    assert_eq!(signals(&world, "1000"), 900);
}

#[tokio::test(start_paused = true)]
async fn a_plugin_woken_all_the_time_is_slowed_down_but_not_for_the_user() {
    let limits = Limits {
        often_for: Duration::from_secs(20),
        ..fake::quick()
    };
    let world = World::with(limits);
    world.fakes.script("todos", || todos("first"));
    world.fakes.script("watcher", || watcher(|_| Ok(())));
    world.install("@a/todos", "todos", TODOS).await;
    world.install("@a/watcher", "watcher", "").await;
    world.up("@a/watcher").await;
    let slowed = |world: &World| {
        world
            .kernel
            .plugins()
            .iter()
            .any(|plugin| &*plugin.id == "@a/watcher" && plugin.slowed)
    };
    for number in 0..460 {
        assert!(!slowed(&world) || number > 390);
        world.call("todos/v1", "tell", json!(number)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(slowed(&world) && world.trouble("slowed down"));
    world.call("todos/v1", "tell", json!("late")).await.unwrap();
    tokio::time::sleep(Duration::from_millis(20)).await;
    world
        .call("todos/v1", "tell", json!("later"))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(signals(&world, "\"later\""), 0);
    world
        .kernel
        .act("@a/watcher", Surface::page("p"), UserAct::default());
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(signals(&world, "\"later\""), 1);
    tokio::time::sleep(Duration::from_secs(21)).await;
    world
        .call("todos/v1", "tell", json!("again"))
        .await
        .unwrap();
    world.until(|world| !slowed(world)).await;
}

#[tokio::test(start_paused = true)]
async fn only_what_the_user_just_did_marks_a_banner() {
    let world = World::new();
    let (outs, open): (Outs<u32>, _) = (Arc::default(), Arc::default());
    let start = |ctx: &mut app_kernel::Ctx| {
        ctx.provide::<ClockV1>(Arc::new(Steady))
            .state(ClockV1::now(), source(&outs, &open))
            .by_user();
        Ok(())
    };
    world.kernel.system("clock", |_| {}, start).unwrap();
    let banner = Surface::new(Point::Banner, "b");
    let puts = banner.clone();
    world.fakes.script("shows", move || {
        let puts = puts.clone();
        let mut update = 0;
        plain(&[], move |message, out| {
            match message {
                Inbound::Start(_) => drop(out.watch("clock/v1", "now", SignalKind::State)),
                Inbound::Signal { body, .. } if body.get() == "1" => {
                    out.call("clock/v1", "set", json!(2), None);
                }
                Inbound::Signal { .. } | Inbound::Visible { .. } | Inbound::Act { .. } => {}
                _ => return Ok(()),
            }
            update += 1;
            out.said.push(Outbound::Put {
                surface: puts.clone(),
                content: fuyu_api::raw(&format!("update {update}")).unwrap(),
            });
            Ok(())
        })
    });
    world.install("@a/one", "shows", "").await;
    world.until(|_| lock(&outs).len() == 1).await;
    let mut revision = 0;
    let mut marks = Vec::new();
    for step in 0..6 {
        match step {
            0 => {}
            1..=3 => lock(&outs)[0].1.send(&step).unwrap(),
            4 => world.kernel.visible("@a/one", banner.clone(), true),
            _ => {
                let act = UserAct::default();
                world.kernel.act("@a/one", banner.clone(), act);
            }
        }
        let placed = |world: &World| world.kernel.placed(Point::Banner).pop();
        world
            .until(|world| placed(world).is_some_and(|now| now.revision > revision))
            .await;
        let now = placed(&world).unwrap();
        revision = now.revision;
        marks.push(now.by_user);
        if step != 1 {
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }
    assert_eq!(marks, [false, false, false, true, false, true]);
}

#[tokio::test(start_paused = true)]
async fn what_a_plugin_holds_is_let_go_when_it_cannot_be_started_again() {
    let world = World::new();
    let (held, open): (Outs<u32>, _) = (Arc::default(), Arc::new(AtomicUsize::new(0)));
    let start = |ctx: &mut app_kernel::Ctx| {
        ctx.provide::<ClockV1>(Arc::new(Steady))
            .own(ClockV1::now(), source(&held, &open));
        Ok(())
    };
    world.kernel.system("clock", |_| {}, start).unwrap();
    world.fakes.script("holder", || {
        plain(&[], |message, out| {
            if let Inbound::Start(_) = message {
                out.watch("clock/v1", "now", SignalKind::State);
            }
            Ok(())
        })
    });
    world.install("@a/holder", "holder", "").await;
    let holds = || open.load(Ordering::SeqCst);
    world.until(|_| holds() == 1).await;

    let failed = || app_kernel::Refusal::Failed("no process".into());
    lock(&world.fakes.refuse).extend(std::iter::repeat_with(failed).take(5));
    let before = world.fakes.launches.load(Ordering::SeqCst);
    let lost = app_kernel::Ending::ProcessLost {
        running: false,
        alone: false,
    };
    world.fakes.end("@a/holder", &lost);
    let tried = |times: usize| before + times;
    world
        .until(|world| world.fakes.launches.load(Ordering::SeqCst) == tried(3))
        .await;
    assert_eq!(holds(), 1);
    world.until(|_| holds() == 0).await;
    assert_eq!(world.fakes.launches.load(Ordering::SeqCst), tried(4));
    world.up("@a/holder").await;
    world.until(|_| holds() == 1).await;
}

#[tokio::test(start_paused = true)]
async fn reusing_a_watch_id_releases_the_old_subscription() {
    let world = World::new();
    let (own, open): (Outs<String>, _) = (Arc::default(), Arc::new(AtomicUsize::new(0)));
    world
        .kernel
        .system(
            "clock",
            |_| {},
            |ctx| {
                ctx.provide::<ClockV1>(Arc::new(Steady))
                    .own(ClockV1::mine(), source(&own, &open));
                Ok(())
            },
        )
        .unwrap();
    world.fakes.script("reuser", || {
        let mut step = 0u32;
        plain(&[], move |message, out| {
            if let Inbound::Act { .. } = message {
                step += 1;
                out.said.push(Outbound::Watch {
                    id: 7,
                    service: "clock/v1".into(),
                    signal: "mine".into(),
                    kind: SignalKind::Event,
                    body: fuyu_api::raw(&format!("p{step}")).unwrap(),
                });
            }
            Ok(())
        })
    });
    world.install("@a/reuser", "reuser", "").await;
    world.up("@a/reuser").await;
    for expected in 1..=5 {
        world
            .kernel
            .act("@a/reuser", Surface::page("p"), UserAct::default());
        world.until(|_| lock(&own).len() == expected).await;
    }
    world.until(|_| open.load(Ordering::SeqCst) == 1).await;
}

#[tokio::test(start_paused = true)]
async fn slowed_clears_on_its_own_and_shared_process_loss_does_not_blame_events() {
    let world = World::with(Limits {
        often_for: Duration::from_secs(10),
        ..fake::quick()
    });
    world.fakes.script("todos", || todos("first"));
    world.fakes.script("watcher", || watcher(|_| Ok(())));
    let losses = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&losses);
    world.fakes.script("bystander", move || {
        let count = Arc::clone(&count);
        watcher(move |body| {
            if body == "innocent" && count.fetch_add(1, Ordering::SeqCst) < 2 {
                return Err(app_kernel::Ending::ProcessLost {
                    running: false,
                    alone: false,
                });
            }
            Ok(())
        })
    });
    world.install("@a/todos", "todos", TODOS).await;
    world.install("@a/watcher", "watcher", "").await;
    world.up("@a/watcher").await;
    let slowed = |world: &World, id: &str| {
        world
            .kernel
            .plugins()
            .iter()
            .any(|plugin| &*plugin.id == id && plugin.slowed)
    };
    for number in 0..240 {
        world.call("todos/v1", "tell", json!(number)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(slowed(&world, "@a/watcher"));
    tokio::time::sleep(Duration::from_secs(11)).await;
    world.until(|world| !slowed(world, "@a/watcher")).await;

    for number in 0..240 {
        world.call("todos/v1", "tell", json!(number)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(slowed(&world, "@a/watcher"));
    world
        .kernel
        .turn_off("@a/watcher", Why::User)
        .await
        .unwrap();
    assert!(!slowed(&world, "@a/watcher"));

    world.install("@a/bystander", "bystander", "").await;
    world.up("@a/bystander").await;
    world
        .call("todos/v1", "tell", json!("innocent"))
        .await
        .unwrap();
    world
        .until(|world| {
            lock(&world.fakes.heard)
                .iter()
                .filter(|(id, text)| &**id == "@a/bystander" && text.contains("\"innocent\""))
                .count()
                == 3
        })
        .await;
}
