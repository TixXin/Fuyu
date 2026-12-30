use std::{
    fs,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use app_kernel::{
    KeyError::{Busy, Conflict, Occupied, Unavailable},
    KeyOutcome::Unchanged,
    KeySnapshot, Status,
    SwitchAction::{Disable, Enable},
    SwitchError, SwitchOutcome, SwitchSnapshot, SwitchStart, Why,
};
use fuyu_api::{
    PluginRuntime::{Node, Rust},
    Surface,
};
use serde_json::json;
use tokio::{sync::oneshot, time::advance};

use super::{A, B, COMMANDS, World, fake, install, lock, notices, open, running, saved, write};

fn owner(world: &World) -> SwitchSnapshot {
    world.kernel.plugins_with_switches().into_iter()
        .find_map(|(_, state)| (state.id() == A).then_some(state))
        .unwrap()
}

fn expired(world: &World, recording: &KeySnapshot, receipt: &KeySnapshot) {
    let k = &world.kernel;
    let count = notices(world);
    let stored = saved(world);
    assert_eq!(k.set_key_if(recording, Some("F6")), Err(Conflict));
    assert_eq!(k.set_key_if_with_receipt(receipt, None), Err(Conflict));
    for old in [recording, receipt] {
        let fresh = k.key_snapshot(old.plugin(), &old.command().id).unwrap();
        assert_eq!(old.override_key(), fresh.override_key());
        assert_ne!(old, &fresh);
        assert_eq!(k.set_key_if_with_receipt(old, fresh.override_key()), Ok((Unchanged, None)));
    }
    assert_eq!(saved(world), stored);
    assert_eq!(notices(world), count);
}

#[tokio::test]
async fn disabling_only_expires_edits_for_the_stopped_installation() {
    for (runtime, other) in [(Rust, Node), (Node, Rust)] {
        let world = running(runtime).await;
        install(&world, B, other, COMMANDS).await;
        let k = &world.kernel;
        let installed = owner(&world);
        let recording = k.key_snapshots().into_iter()
            .find(|key| key.plugin() == A && key.command().id == "list").unwrap();
        let receipt = write(&world, &open(&world), Some(" Control + F8 "));
        let sibling = write(&world, &k.key_snapshot(B, "open").unwrap(), Some("F7"));
        let stored = saved(&world);
        lock(&world.news).clear();

        k.turn_off(A, Why::User).await.unwrap();
        assert_eq!(k.key_snapshot(A, "open"), Err(Unavailable));
        assert_eq!(k.set_key_if(&recording, Some("F6")), Err(Unavailable));
        assert_eq!(k.set_key_if_with_receipt(&receipt, None), Err(Unavailable));
        assert_eq!(k.key_snapshot(B, "open").unwrap(), sibling);
        assert_eq!(notices(&world), 1);
        assert_eq!(saved(&world), stored);

        k.turn_on(A).await.unwrap();
        world.up(A).await;
        assert!(owner(&world).same_installation(&installed));
        assert_eq!(saved(&world), stored);
        assert_eq!(notices(&world), 2);
        expired(&world, &recording, &receipt);
        assert_eq!(k.set_key_if(&receipt, Some("Ctrl+F8")), Err(Conflict));
        assert_eq!(k.key_snapshot(B, "open").unwrap(), sibling);
        assert_eq!(
            k.set_key_if(&sibling, Some("Ctrl+F8")),
            Err(Occupied { plugin: A.into(), command: "open".into() })
        );
        assert_eq!(notices(&world), 2);
        let fresh = open(&world);
        assert_eq!(fresh.key(), Some(" Control + F8 "));
        assert!(fresh.holds_key());
        let changed = write(&world, &fresh, Some("F9"));
        write(&world, &changed, fresh.override_key());
        assert_eq!(saved(&world), stored);
        write(&world, &sibling, None);
        assert_eq!(saved(&world)["keys"], json!({ (A): { "open": " Control + F8 " } }));
        assert_eq!(notices(&world), 5);
    }
}

#[tokio::test(start_paused = true)]
async fn enabling_retries_failed_cleanup_without_reviving_old_edits() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let k = &world.kernel;
        let installed = owner(&world);
        let recording = k.key_snapshot(A, "list").unwrap();
        let receipt = write(&world, &open(&world), Some("F8"));
        let blocked = Arc::new(AtomicBool::new(true));
        let pending = Arc::clone(&blocked);
        k.system_with_result("timer", move |id| {
            if id == A && pending.load(Ordering::SeqCst) {
                return Err("清理失败".into());
            }
            Ok(())
        }, |_| Ok(())).unwrap();

        assert_eq!(
            k.apply_plugin_switch(&installed, Disable).await,
            Ok(SwitchOutcome::DisabledCleanupFailed)
        );
        let off = owner(&world);
        assert!(off.same_installation(&installed) && !off.saved_on());
        assert!(matches!(k.status(A), Some(Status::Broken { .. })));
        assert_eq!(k.key_snapshot(A, "open"), Err(Unavailable));
        assert_eq!(k.apply_plugin_switch(&off, Enable).await, Err(SwitchError::ReleaseFailed));
        assert_eq!(k.set_key_if_with_receipt(&receipt, None), Err(Unavailable));
        assert_eq!(world.fakes.running(A), 0);
        assert_eq!(saved(&world)["keys"], json!({ (A): { "open": "F8" } }));
        assert_eq!(notices(&world), 2);

        blocked.store(false, Ordering::SeqCst);
        assert_eq!(
            k.apply_plugin_switch(&off, Enable).await,
            Ok(SwitchOutcome::Enabled { written: true, start: SwitchStart::Requested })
        );
        world.up(A).await;
        assert!(owner(&world).same_installation(&installed));
        assert_eq!(notices(&world), 3);
        expired(&world, &recording, &receipt);
        let fresh = k.key_snapshot(A, "list").unwrap();
        let changed = write(&world, &fresh, Some("F6"));
        write(&world, &changed, fresh.override_key());
        assert_eq!(saved(&world)["keys"], json!({ (A): { "open": "F8" } }));
        assert_eq!(notices(&world), 5);
    }
}

#[tokio::test]
async fn a_fault_stop_expires_edits_on_both_sides_of_cleanup_even_if_the_roster_was_not_saved() {
    for runtime in [Rust, Node] {
        let mut limits = fake::quick();
        limits.faults = 1;
        let world = World::with(limits);
        install(&world, A, runtime, COMMANDS).await;
        lock(&world.news).clear();
        let k = &world.kernel;
        let installed = owner(&world);
        let receipt = write(&world, &open(&world), Some("F8"));
        let roster = world.inside("roster.json");
        let backup = world.inside("original.json");
        fs::rename(&roster, &backup).unwrap();
        fs::create_dir(&roster).unwrap();
        assert_eq!(k.apply_plugin_switch(&installed, Disable).await, Err(SwitchError::SaveFailed));
        assert_eq!(open(&world), receipt);
        assert_eq!(notices(&world), 1);

        let seen = Arc::new(Mutex::new(None));
        let capture = Arc::clone(&seen);
        let kernel = k.downgrade();
        let undo = receipt.clone();
        k.system("timer", move |id| {
            if id == A {
                let kernel = kernel.upgrade().unwrap();
                let result = kernel.set_key_if_with_receipt(&undo, None);
                *lock(&capture) = Some((result, kernel.key_snapshot(A, "list")));
            }
        }, |_| Ok(())).unwrap();
        world.fakes.end(A, &fake::crash().unwrap_err());
        world.until(|w| matches!(w.kernel.status(A), Some(Status::Off { why: Some(Why::Faults { .. }) }))).await;
        let (attempt, during) = lock(&seen).take().unwrap();
        assert_eq!(attempt, Err(Conflict));
        let during = during.unwrap();
        assert!(owner(&world).saved_on());
        assert_eq!(k.set_key_if(&during, Some("F6")), Err(Unavailable));
        assert_eq!(saved(&world)["keys"], json!({ (A): { "open": "F8" } }));
        assert_eq!(notices(&world), 2);

        fs::remove_dir(&roster).unwrap();
        fs::rename(backup, roster).unwrap();
        k.turn_on(A).await.unwrap();
        world.up(A).await;
        assert!(owner(&world).same_installation(&installed));
        assert_eq!(notices(&world), 3);
        expired(&world, &during, &receipt);
    }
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
        let during = k.key_snapshot(A, "list").unwrap();
        assert_eq!(k.set_key_if(&during, Some("F6")), Err(Busy));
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
        assert!(owner(&world).same_installation(&installed));
        assert_eq!(notices(&world), 2);
        lock(&world.news).clear();
        let fresh = open(&world);
        assert_eq!(fresh.override_key(), None);
        assert_eq!(k.set_key_if(&shown, Some("F8")), Err(Conflict));
        assert_eq!(k.set_key_if_with_receipt(&during, Some("F6")), Err(Conflict));
        assert_eq!(k.set_key_if_with_receipt(&during, None), Ok((Unchanged, None)));
        assert_eq!(saved(&world)["keys"], json!({ (B): { "list": "F7" } }));
        assert_eq!(notices(&world), 0);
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

#[tokio::test(start_paused = true)]
async fn waking_refreshing_and_enabling_an_active_installation_keep_edits_valid() {
    const PAGE: &str = r#"points = [{ kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } }]"#;
    for runtime in [Rust, Node] {
        let world = World::new();
        install(&world, A, runtime, &format!("{COMMANDS}{PAGE}")).await;
        lock(&world.news).clear();
        let k = &world.kernel;
        let recording = k.key_snapshot(A, "list").unwrap();
        let receipt = write(&world, &open(&world), Some("F8"));
        world.until(|w| w.kernel.status(A) == Some(Status::Idle)).await;
        assert_eq!(world.fakes.running(A), 0);
        let launches = world.fakes.launches.load(Ordering::SeqCst);
        k.visible(A, Surface::page("main"), true);
        world.up(A).await;
        assert_eq!(world.fakes.launches.load(Ordering::SeqCst), launches + 1);
        assert_eq!(open(&world), receipt);

        assert_eq!(k.apply_plugin_switch(&owner(&world), Enable).await, Ok(SwitchOutcome::Unchanged));
        assert_eq!(notices(&world), 1);
        k.turn_on(A).await.unwrap();
        k.set_locale("en");
        world.until(|w| w.fakes.launches.load(Ordering::SeqCst) == launches + 2).await;
        world.up(A).await;
        assert_eq!(notices(&world), 2);
        assert_eq!(open(&world), receipt);
        assert_eq!(k.key_snapshot(A, "list").unwrap(), recording);
        write(&world, &recording, Some("F6"));
        write(&world, &receipt, None);
        assert_eq!(saved(&world)["keys"], json!({ (A): { "list": "F6" } }));
        assert_eq!(notices(&world), 4);
    }
}

#[tokio::test]
async fn a_same_version_reinstall_keeps_the_binding_but_never_accepts_the_old_receipt() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let k = &world.kernel;
        let installed = owner(&world);
        let recording = k.key_snapshot(A, "list").unwrap();
        let receipt = write(&world, &open(&world), Some("F8"));
        k.uninstall(A, true).await.unwrap();
        assert_eq!(k.set_key_if_with_receipt(&receipt, None), Err(Unavailable));
        install(&world, A, runtime, COMMANDS).await;
        assert!(!owner(&world).same_installation(&installed));
        lock(&world.news).clear();
        let fresh = open(&world);
        assert_eq!(fresh.override_key(), Some("F8"));
        assert_eq!(k.set_key_if(&recording, Some("F6")), Err(Conflict));
        assert_eq!(k.set_key_if_with_receipt(&receipt, None), Err(Conflict));
        assert_eq!(k.set_key_if_with_receipt(&receipt, Some("F8")), Err(Conflict));
        assert_eq!(saved(&world)["keys"], json!({ (A): { "open": "F8" } }));
        assert_eq!(notices(&world), 0);
        let changed = write(&world, &fresh, Some(""));
        write(&world, &changed, fresh.override_key());
        assert_eq!(saved(&world)["keys"][A]["open"], "F8");
        assert_eq!(notices(&world), 2);
    }
}
