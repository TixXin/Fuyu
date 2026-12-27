mod fake;

use std::{sync::{Arc, Mutex}, time::Duration};

use app_kernel::{Ctx, Patience, Status, Why};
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
    world.until(|_| !lock(&seen).is_empty()).await;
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

#[tokio::test(start_paused = true)]
async fn a_snapshot_waits_for_the_old_copy_to_finish_its_last_write() {
    let world = World::new();
    world.fakes.script("echo", echo);
    let file = world.inside("data/@a/echo/last");
    let (finish, ready) = tokio::sync::oneshot::channel();
    let (waiting, waits) = tokio::sync::oneshot::channel();
    *lock(&world.fakes.leaving) = Some(Box::pin(async move {
        waiting.send(()).unwrap();
        ready.await.unwrap();
        std::fs::write(file, "finished").unwrap();
    }));
    world.install("@a/echo", "echo", ECHO).await;
    world.up("@a/echo").await;
    let next = world.package("@a/echo", "2.0.0", "echo", ECHO);
    let kernel = Arc::clone(&world.kernel);
    let update = tokio::spawn(async move { kernel.install(next, false, Patience::User).await });
    tokio::time::timeout(Duration::from_secs(5), waits).await.unwrap().unwrap();
    assert!(world.kernel.snapshots("@a/echo").is_empty());
    finish.send(()).unwrap();
    update.await.unwrap().unwrap();
    let name = world.kernel.snapshots("@a/echo").remove(0).name;
    let saved = world.inside(&format!("snapshots/@a/echo/{name}/data/last"));
    assert_eq!(std::fs::read_to_string(saved).unwrap(), "finished");
}

#[tokio::test]
async fn a_cleanup_can_query_services_and_a_stalled_step_has_a_deadline() {
    let world = World::with(app_kernel::Limits {
        stop: Duration::from_millis(500),
        ..fake::quick()
    });
    let kernel = world.kernel.downgrade();
    let (tell, heard) = std::sync::mpsc::channel();
    let (free, blocked) = std::sync::mpsc::channel();
    let blocked = Mutex::new(blocked);
    world.kernel.system("cleanup", |_| {}, move |ctx| {
        ctx.run_ended(move |_| {
            let kernel = kernel.upgrade().unwrap();
            let (query, result) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = query.send(kernel.offers("unknown/v1"));
            });
            tell.send(result.recv_timeout(Duration::from_secs(1))).unwrap();
        });
        ctx.run_ended(move |_| {
            let _ = lock(&blocked).recv_timeout(Duration::from_secs(5));
        });
        Ok(())
    }).unwrap();
    world.fakes.script("echo", echo);
    world.install("@a/echo", "echo", ECHO).await;
    world.up("@a/echo").await;
    let stop = world.kernel.turn_off("@a/echo", Why::User);
    let result = tokio::time::timeout(Duration::from_secs(3), stop).await;
    let _ = free.send(());
    result.unwrap().unwrap();
    assert_eq!(heard.try_recv(), Ok(Ok(false)));
    assert!(world.trouble("cleanup timed out"));
}

#[tokio::test(start_paused = true)]
async fn close_cleans_each_registration_once_in_reverse_even_after_a_panic() {
    let world = World::new();
    let seen = Arc::new(Mutex::new(Vec::new()));
    for module in ["first", "last"] {
        world.kernel.system(module, |_| {}, |ctx| {
            for number in 1..=3 {
                let seen = Arc::clone(&seen);
                ctx.run_ended(move |_| {
                    lock(&seen).push((module, number));
                    assert_ne!(number, 2, "one step failed");
                });
            }
            Ok(())
        }).unwrap();
    }
    world.fakes.script("echo", echo);
    world.install("@a/echo", "echo", ECHO).await;
    world.up("@a/echo").await;
    let closed = world.kernel.downgrade();
    world.kernel.close().await;
    assert!(world.trouble("one step failed"));
    drop(world);
    tokio::time::timeout(Duration::from_secs(5), async {
        while closed.upgrade().is_some() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }).await.unwrap();
    assert_eq!(*lock(&seen), [
        ("last", 3), ("last", 2), ("last", 1),
        ("first", 3), ("first", 2), ("first", 1),
    ]);
}

#[tokio::test(start_paused = true)]
async fn a_failed_release_is_reported_and_only_that_step_is_retried() {
    let world = World::new();
    let seen = watched(&world);
    let attempts = Arc::new(Mutex::new(0));
    let count = Arc::clone(&attempts);
    world.kernel.system_with_result("timer", move |_| {
        let mut count = lock(&count);
        *count += 1;
        match *count {
            1 => Err("not saved".into()),
            2 => panic!("interrupted cleanup"),
            _ => Ok(()),
        }
    }, |_| Ok(())).unwrap();
    world.fakes.script("echo", echo);
    world.install("@a/echo", "echo", ECHO).await;
    world.up("@a/echo").await;
    let error = world.kernel.turn_off("@a/echo", Why::User).await.unwrap_err();
    assert!(error.contains("timer: not saved"));
    assert!(matches!(world.kernel.status("@a/echo"), Some(Status::Broken { .. })));
    world.until(|world| matches!(world.kernel.status("@a/echo"), Some(Status::Off { .. }))).await;
    assert!(world.trouble("interrupted cleanup"));
    assert_eq!(*lock(&attempts), 3);
    assert_eq!(*lock(&seen), ["ended @a/echo", "released @a/echo"]);
}

#[tokio::test]
async fn a_timed_out_release_must_finish_before_reenable_or_uninstall_and_is_never_started_twice() {
    let world = World::with(app_kernel::Limits {
        stop: Duration::from_millis(150),
        ..fake::quick()
    });
    let (free, wait) = std::sync::mpsc::channel();
    let wait = Mutex::new(wait);
    let runs = Arc::new(Mutex::new(0));
    let seen = Arc::clone(&runs);
    world.kernel.system_with_result("timer", move |_| {
        *lock(&seen) += 1;
        lock(&wait).recv_timeout(Duration::from_secs(10)).map_err(|error| error.to_string())
    }, |_| Ok(())).unwrap();
    let id = "@a/echo";
    world.fakes.script("echo", echo);
    world.install(id, "echo", ECHO).await;
    world.up(id).await;
    assert!(world.kernel.uninstall(id, false).await.unwrap_err().contains("cleanup timed out"));
    assert!(world.kernel.uninstall(id, false).await.is_err());
    assert!(world.kernel.turn_on(id).await.is_err());
    assert_eq!(world.fakes.running(id), 0);
    assert_eq!(world.kernel.plugins().len(), 1);
    free.send(()).unwrap();
    world.kernel.uninstall(id, false).await.unwrap();
    assert_eq!(*lock(&runs), 1);
    assert!(world.kernel.plugins().is_empty());
}
