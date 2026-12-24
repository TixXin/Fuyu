mod fake;

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use app_kernel::{Holder, Status, Which, Why};
use fake::{World, echo, plain, quiet};
use fuyu_api::{BoxFuture, Caller, Failure, Inbound, Out, Outbound, raw, service};
use serde_json::json;

service! {
    pub trait Echo as EchoV1 = "echo/v1" {
        async fn say(String) -> serde_json::Value;
        stream fn count(u32) -> u32;
    }
}

const ECHO: &str = "provides = [\"echo/v1\"]";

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
    assert_eq!(answers(&world).await.unwrap(), "other");
    world.kernel.turn_off("@a/other", Why::User).await.unwrap();
    assert!(answers(&world).await.unwrap_err().is(Failure::NOT_READY));
    world.kernel.uninstall("@a/other", false).await.unwrap();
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
