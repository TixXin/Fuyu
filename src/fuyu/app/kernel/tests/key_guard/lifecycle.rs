use std::{
    sync::{Mutex, atomic::Ordering, mpsc},
    time::Duration,
};

use app_kernel::{
    KeyError::{Busy, Occupied, Unavailable},
    KeySnapshot, Status, SwitchSnapshot,
};
use fuyu_api::PluginRuntime::{Node, Rust};
use serde_json::json;
use tokio::{sync::oneshot, time::advance};

use super::{A, B, COMMANDS, World, fake, install, lock, notices, open, running, saved, write};

fn owner(world: &World) -> SwitchSnapshot {
    world.kernel.plugins_with_switches().into_iter()
        .find_map(|(_, state)| (state.id() == A).then_some(state))
        .unwrap()
}

fn refused(world: &World, installed: &SwitchSnapshot, shown: &KeySnapshot, other: &KeySnapshot) {
    let k = &world.kernel;
    let kept = owner(world);
    assert!(kept.same_installation(installed));
    assert!(kept.saved_on() && !kept.paused() && !kept.runtime_blocked() && !kept.update_pending());
    assert_eq!(world.fakes.running(A), 0);
    let count = notices(world);
    assert_eq!(k.set_key_if(shown, Some("F8")), Err(Unavailable));
    assert_eq!(k.set_key_if_with_receipt(shown, None), Err(Unavailable));
    assert_eq!(k.key_snapshot(A, "open"), Err(Unavailable));
    let editable = k.key_snapshots();
    assert_eq!(editable.len(), 2);
    assert!(editable.iter().all(|snapshot| snapshot.plugin() == B));
    assert_eq!(&k.key_snapshot(B, "open").unwrap(), other);
    assert!(k.commands().iter().any(|row| &*row.plugin == A && row.holds_key));
    assert_eq!(
        k.set_key_if_with_receipt(other, shown.default_key()),
        Err(Occupied { plugin: A.into(), command: "open".into() })
    );
    assert_eq!(notices(world), count);
}

#[tokio::test(start_paused = true)]
async fn failed_uninstall_leaves_a_live_channel_but_no_editable_commands_until_enabled() {
    for (runtime, other) in [(Rust, Node), (Node, Rust)] {
        let limits = fake::quick();
        let stop = limits.stop;
        let world = World::with(limits);
        install(&world, A, runtime, COMMANDS).await;
        install(&world, B, other, COMMANDS).await;
        let k = &world.kernel;
        let installed = owner(&world);
        let shown = open(&world);
        let b = k.key_snapshot(B, "open").unwrap();
        let list = k.key_snapshot(B, "list").unwrap();
        assert!(shown.holds_key());
        assert_eq!(b.held_by(), Some(&shown.command().title));

        let (entered, started) = oneshot::channel();
        let (free, wait) = mpsc::channel();
        let release = Mutex::new(Some((entered, wait)));
        k.system_with_result("timer", move |id| {
            if id == A {
                let (entered, wait) = lock(&release).take().unwrap();
                entered.send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(10)).map_err(|error| error.to_string())?;
            }
            Ok(())
        }, |_| Ok(())).unwrap();
        lock(&world.news).clear();
        let uninstall = k.uninstall(A, false);
        tokio::pin!(uninstall);
        tokio::select! {
            result = &mut uninstall => panic!("卸载未等清理就返回了 {result:?}"),
            entered = started => entered.unwrap(),
        }
        assert_eq!(k.set_key_if_with_receipt(&shown, Some("F8")), Err(Busy));
        advance(stop + Duration::from_millis(1)).await;
        assert!(uninstall.await.unwrap_err().contains("cleanup timed out"));
        assert!(matches!(k.status(A), Some(Status::Broken { .. })));
        refused(&world, &installed, &shown, &b);
        assert!(!world.inside("keys.json").exists());
        assert!(!world.inside("keys.last.json").exists());
        assert_eq!(notices(&world), 0);
        let sibling = write(&world, &list, Some("F7"));

        free.send(()).unwrap();
        world.until(|w| w.kernel.status(A) == Some(Status::Off { why: None })).await;
        refused(&world, &installed, &shown, &b);
        assert_eq!(saved(&world)["keys"], json!({ (B): { "list": "F7" } }));
        assert_eq!(notices(&world), 1);

        k.turn_on(A).await.unwrap();
        world.up(A).await;
        lock(&world.news).clear();
        let fresh = open(&world);
        assert_eq!(fresh.override_key(), None);
        write(&world, &fresh, Some("F8"));
        assert_eq!(k.key_snapshot(B, "list").unwrap(), sibling);
        assert_eq!(saved(&world)["keys"], json!({ (A): { "open": "F8" }, (B): { "list": "F7" } }));
        assert_eq!(notices(&world), 1);
    }
}

#[tokio::test(start_paused = true)]
async fn idle_does_not_invalidate_a_command_or_require_a_running_copy() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let k = &world.kernel;
        let shown = open(&world);
        world.until(|w| w.kernel.status(A) == Some(Status::Idle)).await;
        assert_eq!(world.fakes.running(A), 0);
        let launches = world.fakes.launches.load(Ordering::SeqCst);
        assert_eq!(open(&world), shown);
        let mine = write(&world, &shown, Some("F8"));
        assert_eq!(world.fakes.launches.load(Ordering::SeqCst), launches);
        assert_eq!(k.status(A), Some(Status::Idle));
        assert_eq!(notices(&world), 1);
        k.close().await;
        assert_eq!(k.set_key_if_with_receipt(&mine, None), Err(Unavailable));
        assert_eq!(saved(&world)["keys"][A]["open"], "F8");
        assert_eq!(notices(&world), 1);
    }
}
