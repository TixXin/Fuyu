mod fake;

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use app_kernel::{Holder, Status, Which, Why};
use fake::{World, echo, lock, plain, quiet};
use fuyu_api::{
    BoxFuture, Caller, Failure, Inbound, Out, Outbound, Surface, UserAct, raw, service,
};
use serde_json::json;

service! {
    pub trait Echo as EchoV1 = "echo/v1" {
        async fn say(String) -> serde_json::Value;
        stream fn count(u32) -> u32;
    }
}

const ECHO: &str = "provides = [\"echo/v1\"]";

service! {
    pub trait Timed as TimedV1 = "echo/v1" {
        async fn long(()) -> (), within 120;
        stream fn short(()) -> u32, within 2;
        async fn ordinary(()) -> ();
    }
}

#[tokio::test(start_paused = true)]
async fn typed_calls_from_the_host_use_the_method_limit_or_the_configured_default() {
    let mut limits = fake::quick();
    limits.call = Duration::from_secs(9);
    let world = World::with(limits);
    world.fakes.script("silent", || plain(&["echo/v1"], |_, _| Ok(())));
    world.install("@a/echo", "silent", ECHO).await;
    let typed = world.kernel.service::<TimedV1>();
    let out = Out::new(fuyu_api::Parts::default());
    for (call, seconds) in [
        (typed.long(Caller::default(), ()), 120),
        (typed.short(Caller::default(), (), out), 2),
        (typed.ordinary(Caller::default(), ()), 9),
    ] {
        let before = tokio::time::Instant::now();
        assert!(call.await.unwrap_err().is(Failure::TIMEOUT));
        assert_eq!(before.elapsed().as_secs(), seconds);
    }
}

#[tokio::test(start_paused = true)]
async fn nothing_installed_is_fine() {
    let world = World::new();
    world.kernel.start(Which::All).await;
    assert!(world.kernel.plugins().is_empty());
    let missing = world.call("echo/v1", "say", json!(1)).await.unwrap_err();
    assert!(missing.is(Failure::NOT_READY));
    assert_eq!(world.kernel.holder("echo/v1"), Holder::Nobody);
    world.kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_service_answers_the_same_by_type_and_by_name() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.install("@a/echo", "echo", ECHO).await;
    let by_name = world.call("echo/v1", "say", json!("hi")).await.unwrap();
    let typed = world.kernel.service::<EchoV1>();
    assert_eq!(
        typed.say(Caller::default(), "hi".into()).await.unwrap(),
        by_name
    );
    assert_eq!(by_name["body"], "hi");
    let missing = world.call("echo/v1", "sing", json!(1)).await.unwrap_err();
    assert!(missing.is(Failure::NO_METHOD));
}

#[tokio::test(start_paused = true)]
async fn a_call_waits_for_a_starting_plugin_and_fails_at_once_for_one_that_is_off() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.install("@a/echo", "echo", ECHO).await;
    assert_ne!(world.kernel.status("@a/echo"), Some(Status::Running));
    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
    world.kernel.turn_off("@a/echo", Why::User).await.unwrap();
    let before = tokio::time::Instant::now();
    let failure = world.call("echo/v1", "say", json!(1)).await.unwrap_err();
    assert!(failure.is(Failure::NOT_READY) && failure.message.contains("@a/echo"));
    assert!(before.elapsed() < Duration::from_millis(50));
    let world = world.again().await;
    assert!(
        world
            .call("echo/v1", "say", json!(1))
            .await
            .unwrap_err()
            .is(Failure::NOT_READY)
    );
    world.kernel.turn_on("@a/echo").await.unwrap();
    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn a_plugin_that_never_finishes_starting_does_not_hold_its_callers() {
    let world = World::new();
    world.fakes.script("stuck", || Box::new(|_, _| Ok(())));
    world.install("@a/echo", "stuck", ECHO).await;
    let before = tokio::time::Instant::now();
    let failure = world.call("echo/v1", "say", json!(1)).await.unwrap_err();
    assert!(failure.is(Failure::NOT_READY));
    assert!(before.elapsed() < Duration::from_secs(6));
    world
        .until(|world| {
            matches!(
                world.kernel.status("@a/echo"),
                Some(Status::Off {
                    why: Some(Why::Faults { .. })
                })
            )
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn a_broken_call_is_told_once_and_never_done_again() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.install("@a/echo", "echo", ECHO).await;
    world.up("@a/echo").await;
    let failure = world.call("echo/v1", "crash", json!(1)).await.unwrap_err();
    assert!(failure.is(Failure::PEER_GONE));
    assert!(world.call("echo/v1", "say", json!(2)).await.is_ok());
    assert_eq!(world.heard("@a/echo", "\"crash\""), 1);
}

#[tokio::test(start_paused = true)]
async fn giving_up_reaches_the_provider() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.install("@a/echo", "echo", ECHO).await;
    world.up("@a/echo").await;
    let late = world
        .kernel
        .call("echo/v1", "never", b"1".to_vec(), Duration::from_secs(3))
        .await
        .unwrap_err();
    assert!(late.is(Failure::TIMEOUT));
    world
        .until(|world| world.heard("@a/echo", "\"cancel\"") == 1)
        .await;
    let call = world
        .kernel
        .call("echo/v1", "never", b"1".to_vec(), Duration::from_secs(3));
    let _ = tokio::time::timeout(Duration::from_millis(100), call).await;
    world
        .until(|world| world.heard("@a/echo", "\"cancel\"") == 2)
        .await;
    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn an_answer_in_parts_arrives_in_order() {
    let world = World::new();
    world.fakes.script("count", || {
        plain(&["echo/v1"], |message, out| {
            if let Inbound::Call { id, body, .. } = message {
                let most: u32 = serde_json::from_str(body.get()).unwrap();
                out.said.extend((1..=most).map(|n| Outbound::Part {
                    id: *id,
                    body: raw(&n).unwrap(),
                }));
                out.done(*id, json!(null));
            }
            Ok(())
        })
    });
    world.install("@a/echo", "count", ECHO).await;
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let keep = Arc::clone(&seen);
    let parts = fuyu_api::Parts::new(Arc::new(move |body| {
        keep.lock().unwrap().push(String::from_utf8(body).unwrap())
    }));
    world
        .kernel
        .service::<EchoV1>()
        .count(Caller::default(), 4, Out::new(parts))
        .await
        .unwrap();
    assert_eq!(*seen.lock().unwrap(), ["1", "2", "3", "4"]);
}

fn relay(serves: &'static [&'static str], to: &'static str) -> fake::Act {
    let mut asked = std::collections::HashMap::new();
    plain(serves, move |message, out| {
        match message {
            Inbound::Call { id, body, .. } => {
                let left: u64 = serde_json::from_str(body.get()).unwrap();
                if left == 0 {
                    out.done(*id, json!("bottom"));
                } else {
                    asked.insert(out.call(to, "go", json!(left - 1), Some(*id)), *id);
                }
            }
            Inbound::Done { id, body } => {
                let answer = serde_json::from_str(body.get()).unwrap();
                out.done(asked.remove(id).unwrap(), answer);
            }
            Inbound::Failed { id, failure } => {
                out.said.push(Outbound::Failed {
                    id: asked.remove(id).unwrap(),
                    failure: failure.clone(),
                });
            }
            _ => {}
        }
        Ok(())
    })
}

#[tokio::test(start_paused = true)]
async fn two_plugins_can_call_each_other_but_not_for_ever() {
    let world = World::new();
    world
        .fakes
        .script("ping", || relay(&["ping/v1"], "pong/v1"));
    world
        .fakes
        .script("pong", || relay(&["pong/v1"], "ping/v1"));
    world
        .install("@a/ping", "ping", "provides = [\"ping/v1\"]")
        .await;
    world
        .install("@a/pong", "pong", "provides = [\"pong/v1\"]")
        .await;
    assert_eq!(
        world.call("ping/v1", "go", json!(10)).await.unwrap(),
        "bottom"
    );
    let failure = world.call("ping/v1", "go", json!(1000)).await.unwrap_err();
    assert!(failure.is("too-deep"), "{failure}");
    assert!(world.trouble("@a/ping → @a/pong"));
    assert_eq!(
        world.call("ping/v1", "go", json!(3)).await.unwrap(),
        "bottom"
    );
}

#[tokio::test(start_paused = true)]
async fn the_provider_can_be_changed_without_touching_anyone_else() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.fakes.script("other", || {
        plain(&["echo/v1"], |message, out| {
            if let Inbound::Call { id, .. } = message {
                out.done(*id, json!("other"));
            }
            Ok(())
        })
    });
    world.install("@z/echo", "echo", ECHO).await;
    world.install("@a/other", "other", ECHO).await;
    world.up("@a/other").await;
    world.up("@z/echo").await;
    let answers = async |world: &World| world.call("echo/v1", "say", json!(1)).await;
    assert_ne!(answers(&world).await.unwrap(), "other");
    let world = world.again().await;
    assert_ne!(answers(&world).await.unwrap(), "other");
    world.kernel.choose("echo/v1", "@a/other").unwrap();
    world.up("@a/other").await;
    let names = ["echo/v1".into(), "echo/v2".into()];
    let snapshot = world.kernel.resolve_services(&names);
    assert_eq!(snapshot[0].provider.as_deref(), Some("@a/other"));
    assert_eq!(snapshot[0].phase, app_kernel::ServicePhase::Ready);
    assert_eq!(snapshot[1].phase, app_kernel::ServicePhase::Missing);
    assert_eq!(snapshot[1].provider, None);
    assert!(world.call("echo/v2", "say", json!(1)).await.unwrap_err().is(Failure::NOT_READY));
    assert_eq!(answers(&world).await.unwrap(), "other");
    world.kernel.turn_off("@a/other", Why::User).await.unwrap();
    assert_eq!(world.kernel.resolve_services(&names)[0].phase, app_kernel::ServicePhase::Off);
    assert!(answers(&world).await.unwrap_err().is(Failure::NOT_READY));
    world.kernel.uninstall("@a/other", false).await.unwrap();
    assert_eq!(world.kernel.resolve_services(&names)[0].phase, app_kernel::ServicePhase::Missing);
    assert!(answers(&world).await.unwrap_err().is(Failure::NOT_READY));
    world.kernel.choose("echo/v1", "@z/echo").unwrap();
    assert_ne!(answers(&world).await.unwrap(), "other");
}

#[tokio::test(start_paused = true)]
async fn a_service_without_data_of_its_own_falls_back_by_itself() {
    let world = World::new();
    world.fakes.script("spare", || {
        plain(&["spare/v1"], |message, out| {
            if let Inbound::Call { id, .. } = message {
                out.done(*id, json!("ok"));
            }
            Ok(())
        })
    });
    for id in ["@a/one", "@a/two"] {
        world
            .install(id, "spare", "provides = [\"spare/v1\"]")
            .await;
    }
    world.kernel.turn_off("@a/one", Why::User).await.unwrap();
    assert_eq!(
        world.kernel.holder("spare/v1"),
        Holder::Plugin("@a/two".into())
    );
    assert_eq!(world.call("spare/v1", "x", json!(1)).await.unwrap(), "ok");
}

struct Slow(Arc<AtomicUsize>);

struct Running(Arc<AtomicUsize>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Echo for Slow {
    fn say(
        &self,
        caller: Caller,
        request: String,
    ) -> BoxFuture<'_, Result<serde_json::Value, Failure>> {
        Box::pin(async move {
            self.0.fetch_add(1, Ordering::SeqCst);
            let _running = Running(Arc::clone(&self.0));
            match request.as_str() {
                "panic" => panic!("on purpose"),
                "now" => Ok(json!(caller.plugin())),
                _ => std::future::pending().await,
            }
        })
    }

    fn count(
        &self,
        _caller: Caller,
        _request: u32,
        _out: Out<u32>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test(start_paused = true)]
async fn the_main_programs_own_services_are_called_the_same_way_and_let_go_with_the_caller() {
    let world = World::new();
    let (running, released) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (api, count) = (Arc::new(Slow(Arc::clone(&running))), Arc::clone(&released));
    let release = move |_: &str| {
        count.fetch_add(1, Ordering::SeqCst);
    };
    world
        .kernel
        .system("echo", release, |ctx| {
            ctx.provide::<EchoV1>(api);
            Ok(())
        })
        .unwrap();
    let twice = world.kernel.system(
        "echo",
        |_| {},
        |ctx| {
            ctx.provide::<EchoV1>(Arc::new(Slow(Arc::default())));
            Ok(())
        },
    );
    assert!(twice.is_err());
    assert!(
        world
            .kernel
            .system("bad", |_| {}, |_| panic!("no luck"))
            .unwrap_err()
            .contains("no luck")
    );

    world.fakes.script("caller", || {
        plain(&[], |message, out| {
            if let Inbound::Start(_) = message {
                for body in ["now", "panic", "wait"] {
                    out.call("echo/v1", "say", json!(body), None);
                }
            }
            Ok(())
        })
    });
    world.install("@a/caller", "caller", "").await;
    world
        .until(|world| {
            world.heard("@a/caller", "\"body\":\"@a/caller\"") == 1
                && world.heard("@a/caller", "on purpose") == 1
        })
        .await;
    assert_eq!(running.load(Ordering::SeqCst), 1);
    world.kernel.turn_off("@a/caller", Why::User).await.unwrap();
    world.until(|_| running.load(Ordering::SeqCst) == 0).await;
    assert_eq!(released.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn one_plugin_cannot_have_too_many_calls_waiting() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.fakes.script("greedy", || {
        plain(&[], |message, out| {
            if let Inbound::Start(_) = message {
                for _ in 0..70 {
                    out.call("echo/v1", "never", json!(1), None);
                }
            }
            Ok(())
        })
    });
    world.fakes.script("quiet", quiet);
    world.install("@a/echo", "echo", ECHO).await;
    world.install("@a/greedy", "greedy", "").await;
    world
        .until(|world| {
            world.heard("@a/greedy", "busy") == 6 && world.heard("@a/echo", "never") == 64
        })
        .await;
    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
}

struct Asker(Arc<Mutex<Vec<bool>>>);

impl Echo for Asker {
    fn say(&self, caller: Caller, _: String) -> BoxFuture<'_, Result<serde_json::Value, Failure>> {
        lock(&self.0).push(caller.by_user);
        Box::pin(async { Ok(json!(null)) })
    }

    fn count(&self, _: Caller, _: u32, _: Out<u32>) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test(start_paused = true)]
async fn a_capability_knows_whether_the_user_caused_a_call() {
    let world = World::new();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let asker = Arc::new(Asker(Arc::clone(&heard)));
    let start = |ctx: &mut app_kernel::Ctx| {
        ctx.provide::<EchoV1>(asker);
        Ok(())
    };
    world.kernel.system("echo", |_| {}, start).unwrap();
    world.fakes.script("middle", || {
        plain(&["middle/v1"], |message, out| {
            if let Inbound::Call { id, .. } = message {
                out.call("echo/v1", "say", json!("on"), Some(*id));
                out.done(*id, json!(null));
            }
            Ok(())
        })
    });
    let kept = Arc::new(Mutex::new(None));
    world.fakes.script("asks", move || {
        let kept = Arc::clone(&kept);
        plain(&[], move |message, out| {
            match message {
                Inbound::Start(start) => {
                    out.call("echo/v1", "say", json!("start"), Some(start.id));
                }
                Inbound::Act { seq, .. } => {
                    *lock(&kept) = Some(*seq);
                    out.call("echo/v1", "say", json!("clicked"), Some(*seq));
                    out.call("echo/v1", "say", json!("unsaid"), None);
                    out.call("middle/v1", "pass", json!(null), Some(*seq));
                }
                Inbound::Command { id, .. } => {
                    out.call("echo/v1", "say", json!("command"), Some(*id));
                    out.done(*id, json!(null));
                }
                Inbound::Visible { .. } => {
                    out.call("echo/v1", "say", json!("late"), *lock(&kept));
                }
                _ => {}
            }
            Ok(())
        })
    });
    world
        .install("@a/middle", "middle", "provides = [\"middle/v1\"]")
        .await;
    world.up("@a/middle").await;
    world.install("@a/asks", "asks", "").await;
    world.until(|_| lock(&heard).len() == 1).await;
    let page = Surface::page("p");
    world
        .kernel
        .act("@a/asks", page.clone(), UserAct::default());
    world.until(|_| lock(&heard).len() == 4).await;
    world.kernel.command("@a/asks", "go", None).await.unwrap();
    world.until(|_| lock(&heard).len() == 5).await;
    tokio::time::sleep(Duration::from_secs(11)).await;
    world.kernel.visible("@a/asks", page, true);
    world.until(|_| lock(&heard).len() == 6).await;
    let mut heard = lock(&heard).clone();
    heard[1..4].sort_unstable();
    assert_eq!(heard, [false, false, true, true, true, false]);
}

#[tokio::test(start_paused = true)]
async fn nobody_answers_for_the_user_until_one_is_chosen() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    world.install("@a/one", "quiet", "").await;
    world.install("@a/two", "quiet", "").await;
    let deputy = |world: &World| world.kernel.deputy().map(|id| id.to_string());
    assert_eq!(deputy(&world), None);
    assert!(world.kernel.choose_deputy(Some("@a/none")).is_err());
    world.kernel.choose_deputy(Some("@a/two")).unwrap();
    let world = world.again().await;
    assert_eq!(deputy(&world).as_deref(), Some("@a/two"));
    world.kernel.turn_off("@a/two", Why::User).await.unwrap();
    assert_eq!(deputy(&world), None);
    assert!(world.kernel.choose_deputy(Some("@a/two")).is_err());
    world.kernel.turn_on("@a/two").await.unwrap();
    assert_eq!(deputy(&world), None);
    world.kernel.choose_deputy(Some("@a/two")).unwrap();
    assert_eq!(world.kernel.deputies().now(), world.kernel.deputy());
    assert_eq!(deputy(&world).as_deref(), Some("@a/two"));
    world.kernel.choose_deputy(None).unwrap();
    assert_eq!(deputy(&world), None);
    world.kernel.choose_deputy(Some("@a/one")).unwrap();
    world.kernel.uninstall("@a/one", true).await.unwrap();
    world.install("@a/one", "quiet", "").await;
    assert_eq!(deputy(&world), None);
}

struct Sealed(Arc<Mutex<Vec<(String, bool, bool)>>>);

impl Echo for Sealed {
    fn say(
        &self,
        caller: Caller,
        said: String,
    ) -> BoxFuture<'_, Result<serde_json::Value, Failure>> {
        let there = caller.click.is_some();
        let took = caller.click.is_some_and(|click| click.take("the-seal"));
        lock(&self.0).push((said, there, took));
        Box::pin(async { Ok(json!(null)) })
    }

    fn count(&self, _: Caller, _: u32, _: Out<u32>) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test(start_paused = true)]
async fn a_press_of_a_sealed_button_is_handed_on_once_and_only_directly() {
    let world = World::new();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let sealed = Arc::new(Sealed(Arc::clone(&heard)));
    let start = |ctx: &mut app_kernel::Ctx| {
        ctx.provide::<EchoV1>(sealed);
        Ok(())
    };
    world.kernel.system("echo", |_| {}, start).unwrap();
    world.fakes.script("middle", || {
        plain(&["middle/v1"], |message, out| {
            if let Inbound::Call { id, .. } = message {
                out.call("echo/v1", "say", json!("passed on"), Some(*id));
                out.done(*id, json!(null));
            }
            Ok(())
        })
    });
    let told = Arc::new(Mutex::new(Vec::new()));
    let acts = Arc::clone(&told);
    world.fakes.script("asks", move || {
        let acts = Arc::clone(&acts);
        plain(&[], move |message, out| {
            match message {
                Inbound::Act { seq, act, .. } => {
                    lock(&acts).push((*seq, serde_json::to_string(act).unwrap()));
                    match act.value.as_ref().and_then(|value| value.as_str()) {
                        Some("through") => {
                            out.call("middle/v1", "pass", json!(null), Some(*seq));
                        }
                        Some(name) => {
                            out.call("echo/v1", "say", json!(name), Some(*seq));
                            out.call("echo/v1", "say", json!(name), Some(*seq));
                        }
                        None => {}
                    }
                }
                Inbound::Visible { .. } => {
                    let first = lock(&acts).last().map(|(seq, _)| *seq);
                    out.call("echo/v1", "say", json!("late"), first);
                }
                _ => {}
            }
            Ok(())
        })
    });
    world
        .install("@a/middle", "middle", "provides = [\"middle/v1\"]")
        .await;
    world.up("@a/middle").await;
    world.install("@a/asks", "asks", "").await;
    world.up("@a/asks").await;
    let page = Surface::page("p");
    let press = |name: &str, seal: &str| {
        let act = UserAct {
            value: Some(json!(name)),
            ..UserAct::default()
        };
        let seal = seal.to_owned();
        world.kernel.press("@a/asks", page.clone(), act, seal);
    };
    press("sealed", "the-seal");
    world.until(|_| lock(&heard).len() == 2).await;
    press("other", "another-seal");
    world.until(|_| lock(&heard).len() == 4).await;
    press("plain", "");
    world.until(|_| lock(&heard).len() == 6).await;
    press("through", "the-seal");
    world.until(|_| lock(&heard).len() == 7).await;
    tokio::time::sleep(Duration::from_secs(11)).await;
    world.kernel.visible("@a/asks", page.clone(), true);
    world.until(|_| lock(&heard).len() == 8).await;
    let mut heard = lock(&heard).clone();
    heard[..2].sort_unstable();
    let said = |name: &str, there, took| (name.to_owned(), there, took);
    assert_eq!(
        heard,
        [
            said("sealed", true, false),
            said("sealed", true, true),
            said("other", true, false),
            said("other", true, false),
            said("plain", false, false),
            said("plain", false, false),
            said("passed on", false, false),
            said("late", false, false),
        ]
    );
    assert!(lock(&told).iter().all(|(_, act)| !act.contains("seal\"")));
}

#[tokio::test(start_paused = true)]
async fn the_first_one_installed_takes_the_hooks_until_the_user_chooses() {
    let world = World::new();
    let changes = Arc::new(Mutex::new(0));
    let heard = Arc::clone(&changes);
    let start = move |ctx: &mut app_kernel::Ctx| {
        ctx.holders_changed(move || *lock(&heard) += 1);
        Ok(())
    };
    world.kernel.system("relay", |_| {}, start).unwrap();
    world.fakes.script("quiet", quiet);
    const HOOKS: &str = "hooks = [\"claudeCode\"]";
    world.install("@z/first", "quiet", HOOKS).await;
    world.install("@a/other", "quiet", "").await;
    world.install("@a/second", "quiet", HOOKS).await;
    let taker = |world: &World| {
        let taker = world.kernel.deputies().taker("claudeCode");
        taker.map(|id| id.to_string())
    };
    assert_eq!(taker(&world).as_deref(), Some("@z/first"));
    assert_eq!(world.kernel.deputies().taker("codex"), None);
    let choose = |plugin: &str| world.kernel.choose_hooks("claudeCode", plugin);
    assert!(choose("@a/other").is_err());
    let before = *lock(&changes);
    choose("@a/second").unwrap();
    assert!(*lock(&changes) > before);
    let world = world.again().await;
    assert_eq!(taker(&world).as_deref(), Some("@a/second"));
    let hooks = world.kernel.hooks();
    assert_eq!(hooks.len(), 1);
    let able: Vec<&str> = hooks[0].able.iter().map(|id| &**id).collect();
    assert_eq!(able, ["@a/second", "@z/first"]);
    world.kernel.turn_off("@a/second", Why::User).await.unwrap();
    assert_eq!(taker(&world).as_deref(), Some("@z/first"));
    world.kernel.turn_on("@a/second").await.unwrap();
    assert_eq!(taker(&world).as_deref(), Some("@a/second"));
    world.kernel.uninstall("@a/second", true).await.unwrap();
    assert_eq!(taker(&world).as_deref(), Some("@z/first"));
}

#[tokio::test(start_paused = true)]
async fn replies_parts_and_inputs_near_or_above_the_batch_limit_fail_cleanly() {
    let world = World::new();
    world.fakes.script("near", || {
        plain(&["echo/v1"], |message, out| {
            if let Inbound::Call { id, method, .. } = message {
                let huge = "x".repeat(app_kernel::BATCH_LIMIT - 24);
                match method.as_str() {
                    "big_reply" => out.done(*id, json!(huge)),
                    "big_part" => {
                        out.said.push(Outbound::Part { id: *id, body: raw(&huge).unwrap() });
                        out.done(*id, json!(null));
                    }
                    _ => out.done(*id, json!("ok")),
                }
            }
            Ok(())
        })
    });
    world.fakes.script("caller", || {
        let mut asked = std::collections::HashMap::new();
        plain(&["ask/v1"], move |message, out| {
            match message {
                Inbound::Call { id, method, .. } => {
                    asked.insert(out.call("echo/v1", method, json!(null), None), *id);
                }
                Inbound::Done { id, .. } => {
                    if let Some(waiter) = asked.remove(id) {
                        out.done(waiter, json!("done"));
                    }
                }
                Inbound::Failed { id, failure } => {
                    if let Some(waiter) = asked.remove(id) {
                        out.done(waiter, json!(failure.code));
                    }
                }
                _ => {}
            }
            Ok(())
        })
    });
    world.install("@a/near", "near", ECHO).await;
    world.install("@a/caller", "caller", "provides = [\"ask/v1\"]").await;
    assert_eq!(world.call("ask/v1", "big_reply", json!(null)).await.unwrap(), "too-large");
    assert_eq!(world.call("ask/v1", "big_part", json!(null)).await.unwrap(), "too-large");
    let body = vec![b'1'; app_kernel::BATCH_LIMIT - 20];
    let big_call = world.kernel.call("echo/v1", "ok", body, Duration::from_secs(5)).await;
    assert!(big_call.unwrap_err().is("too-large"));
    let input = Some(json!("x".repeat(app_kernel::BATCH_LIMIT - 20)));
    let big_cmd = world.kernel.command("@a/near", "go", input).await.unwrap_err();
    assert!(big_cmd.is("too-large"), "{big_cmd:?}");
    assert_eq!(world.call("echo/v1", "ok", json!(1)).await.unwrap(), "ok");
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_call_that_did_not_fit_the_batch_never_runs() {
    let world = World::new();
    let pending = Arc::new(Mutex::new(None));
    let cancel = Arc::clone(&pending);
    world.fakes.script("cancel", move || {
        let cancel = Arc::clone(&cancel);
        plain(&["echo/v1"], move |message, out| {
            if let Inbound::Call { id, method, .. } = message {
                if method == "first" {
                    drop(lock(&cancel).take().unwrap());
                }
                out.done(*id, json!(null));
            }
            Ok(())
        })
    });
    world.install("@a/echo", "cancel", ECHO).await;
    world.up("@a/echo").await;
    let call = |method, size| {
        let body = serde_json::to_vec(&"x".repeat(size)).unwrap();
        world.kernel.call("echo/v1", method, body, Duration::from_secs(10))
    };
    let mut first = call("first", 512 << 10);
    let mut later = call("cancelled", app_kernel::BATCH_LIMIT - 8192);
    world.kernel.act("@a/echo", Surface::page("p"), UserAct::default());
    std::future::poll_fn(|cx| {
        assert!(first.as_mut().poll(cx).is_pending());
        assert!(later.as_mut().poll(cx).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
    *lock(&pending) = Some(later);
    first.await.unwrap();
    world.call("echo/v1", "last", json!(null)).await.unwrap();
    assert_eq!(world.heard("@a/echo", "cancelled"), 0);
    assert_eq!(world.heard("@a/echo", "\"cancel\""), 0);
}
