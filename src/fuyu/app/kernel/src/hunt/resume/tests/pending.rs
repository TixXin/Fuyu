use std::{
    future::poll_fn,
    sync::{Mutex, atomic::AtomicUsize, mpsc},
    task::Poll,
    time::Duration,
};

use super::{
    Arc, ID, Node, OTHER, Patience, PluginRuntime, Rust, SeqCst, SwitchAction, SwitchError,
    SwitchOutcome, SwitchStart, Which, Why, World, fs, lock, paused, running, snapshot, starts_and_ready,
};
use crate::unit::Msg;

async fn install(world: &World, id: &str, runtime: PluginRuntime) {
    let extra = format!("runtime = \"{}\"", runtime.as_str());
    let folder = world.package(id, "1.0.0", "quiet", &extra);
    if runtime == Node {
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    world.kernel.install(folder, false, Patience::User).await.unwrap();
}

async fn pair(runtime: PluginRuntime) -> World {
    let world = running(runtime).await;
    install(&world, OTHER, if runtime == Rust { Node } else { Rust }).await;
    world.up(OTHER).await;
    world.kernel.begin_hunt().await.unwrap();
    for id in [ID, OTHER] {
        assert_eq!(world.kernel.status(id), Some(paused()));
        starts_and_ready(&world, id, 1);
    }
    world
}

async fn end_while_busy(world: &World) {
    let error = world.kernel.end_hunt().await.unwrap_err();
    assert!(error.contains(ID) && error.contains("busy"), "{error}");
    assert!(world.kernel.hunt().is_none());
    world.up(OTHER).await;
    starts_and_ready(world, OTHER, 2);
    assert_eq!(world.kernel.status(ID), Some(paused()));
    let held = snapshot(world, ID);
    assert!(held.saved_on() && held.paused() && !held.hunted());
    starts_and_ready(world, ID, 1);
    assert!(lock(&world.kernel.0.book).hunting.pauses[ID].waiting.load(SeqCst));
}

async fn resumed(world: &World) {
    world.up(ID).await;
    let on = snapshot(world, ID);
    assert!(on.saved_on() && !on.paused() && !on.update_pending());
    world.kernel.end_hunt().await.unwrap();
    for id in [ID, OTHER] {
        starts_and_ready(world, id, 2);
    }
}

fn hold_second_close(world: &World) -> mpsc::Sender<()> {
    let (send, receive) = mpsc::channel();
    let receive = Mutex::new(receive);
    let calls = AtomicUsize::new(0);
    world.kernel.system("timer", |_| {}, move |ctx| {
        ctx.close_files(move |id| {
            if id == ID && calls.fetch_add(1, SeqCst) == 1 {
                lock(&receive).recv_timeout(Duration::from_secs(10)).unwrap();
            }
        });
        Ok(())
    }).unwrap();
    send
}

#[tokio::test(start_paused = true)]
async fn ending_during_restore_only_resumes_the_original_after_rollback() {
    for runtime in [Rust, Node] {
        for fail in [true, false] {
            let world = pair(runtime).await;
            install(&world, ID, runtime).await;
            let shared = &world.kernel.0;
            let old = snapshot(&world, ID);
            let held = Arc::clone(&lock(&shared.book).hunting.pauses[ID]);
            let name = world.kernel.snapshots(ID).remove(0).name;
            if fail {
                let path = shared.snapshots(ID).join(&name).join("snapshot.json");
                let mut record: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                let present = record["parts"][0].as_bool().unwrap();
                record["parts"][0] = (!present).into();
                fs::write(path, serde_json::to_vec(&record).unwrap()).unwrap();
            }
            let release = hold_second_close(&world);
            let id = Arc::from(ID);
            let mut update = std::pin::pin!(shared.go_back_to(&id, &name));
            poll_fn(|cx| {
                assert!(update.as_mut().poll(cx).is_pending());
                if snapshot(&world, ID).update_pending() { Poll::Ready(()) } else { Poll::Pending }
            }).await;
            release.send(()).unwrap();
            end_while_busy(&world).await;
            let result = update.await;
            world.until(|_| !held.waiting.load(SeqCst)).await;
            if fail {
                let error = result.unwrap_err();
                assert!(error.contains("old one is back") && error.contains("snapshot is incomplete"), "{error}");
                assert!(old.same_installation(&snapshot(&world, ID)));
                resumed(&world).await;
            } else {
                result.unwrap();
                let new = snapshot(&world, ID);
                assert!(!old.same_installation(&new));
                assert!(new.paused() && !new.update_pending());
                starts_and_ready(&world, ID, 1);
                world.kernel.end_hunt().await.unwrap();
                resumed(&world).await;
            }
            world.kernel.close().await;
        }
    }
}

async fn before_mark(world: &World, change: &str) {
    let shared = &world.kernel.0;
    let id = Arc::from(ID);
    let mut update = std::pin::pin!(shared.go_back_to(&id, "missing-snapshot"));
    poll_fn(|cx| {
        assert!(update.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    }).await;
    let unit = lock(&shared.book).units[ID].clone();
    assert!(unit.gate.serial.try_lock().is_err());
    assert!(!snapshot(world, ID).update_pending());
    end_while_busy(world).await;
    let held = Arc::clone(&lock(&shared.book).hunting.pauses[ID]);
    let (replacement, mut inbox) = tokio::sync::mpsc::unbounded_channel();
    match change {
        "repeat" => {
            end_while_busy(world).await;
            for _ in 0..8 {
                shared.hunt_released(&id, &unit.tx);
            }
        }
        "new pause" => lock(&shared.book).remember_pause(&id),
        "channel" => lock(&shared.book).units.get_mut(ID).unwrap().tx = replacement,
        "new hunt" => { world.kernel.begin_hunt().await.unwrap(); }
        "safe" => *lock(&shared.started) = Which::Nothing,
        "off" => lock(&shared.book).roster.plugins.get_mut(ID).unwrap().off = Some(Why::User),
        "unfinished" => lock(&shared.book).roster.plugins.get_mut(ID).unwrap().updating = Some("pending".into()),
        "closing" => shared.closing.store(true, SeqCst),
        "enable" | "none" => {}
        _ => unreachable!(),
    }
    if change == "enable" {
        let saved = snapshot(world, ID);
        let (result, enabled) = tokio::join!(update, world.kernel.apply_plugin_switch(&saved, SwitchAction::Enable));
        assert!(result.is_err());
        assert!(matches!(enabled,
            Err(SwitchError::Conflict)
            | Ok(SwitchOutcome::Enabled { written: false, start: SwitchStart::Requested })
        ));
    } else {
        assert!(update.await.is_err());
    }
    world.until(|_| !held.waiting.load(SeqCst)).await;
    let _settled = unit.gate.serial.lock().await;
    if change == "channel" {
        assert!(inbox.try_recv().is_err());
        lock(&shared.book).units.get_mut(ID).unwrap().tx = unit.tx;
    }
}

#[tokio::test(start_paused = true)]
async fn timeout_before_mark_and_duplicate_releases_wake_only_once() {
    for runtime in [Rust, Node] {
        for change in ["none", "repeat", "enable"] {
            let world = pair(runtime).await;
            before_mark(&world, change).await;
            resumed(&world).await;
            world.kernel.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn stale_waiters_cannot_consume_another_pause_or_override_a_stop() {
    for runtime in [Rust, Node] {
        for change in ["new pause", "channel", "new hunt", "safe", "off", "unfinished", "closing"] {
            let world = pair(runtime).await;
            before_mark(&world, change).await;
            assert!(snapshot(&world, ID).paused(), "{change}");
            assert_eq!(world.kernel.status(ID), Some(paused()));
            starts_and_ready(&world, ID, 1);
            world.kernel.0.closing.store(false, SeqCst);
            world.kernel.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_queued_wake_needs_a_release_receipt_and_does_not_prove_startup() {
    for runtime in [Rust, Node] {
        let world = pair(runtime).await;
        let shared = &world.kernel.0;
        let id = Arc::from(ID);
        let mut update = std::pin::pin!(shared.go_back_to(&id, "missing-snapshot"));
        poll_fn(|cx| {
            assert!(update.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        }).await;
        let (tx, mut inbox) = tokio::sync::mpsc::unbounded_channel();
        let original = {
            let mut book = lock(&shared.book);
            let original = std::mem::replace(&mut book.units.get_mut(ID).unwrap().tx, tx.clone());
            book.remember_pause(&id);
            original
        };
        end_while_busy(&world).await;
        for _ in 0..8 {
            shared.hunt_released(&id, &tx);
        }
        assert!(update.await.is_err());
        let receive = async {
            let Some(Msg::Released(done)) = inbox.recv().await else { panic!() };
            assert!(snapshot(&world, ID).paused());
            assert!(inbox.try_recv().is_err());
            done.send(Ok(())).unwrap();
            let Some(Msg::On { package, start: true }) = inbox.recv().await else { panic!() };
            assert!(Arc::ptr_eq(&package, &lock(&shared.book).packages[ID]));
        };
        tokio::time::timeout(Duration::from_secs(5), receive).await.unwrap();
        assert!(!snapshot(&world, ID).paused());
        assert_eq!(world.kernel.status(ID), Some(paused()));
        assert_eq!(world.fakes.running(ID), 0);
        starts_and_ready(&world, ID, 1);
        assert!(inbox.try_recv().is_err());
        lock(&shared.book).units.get_mut(ID).unwrap().tx = original;
        world.kernel.close().await;
    }
}
