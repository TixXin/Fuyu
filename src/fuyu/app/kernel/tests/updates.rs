mod fake;

use std::{fs, sync::Arc, time::Duration};

use app_kernel::{Holder, Patience, Status, Why};
use fake::{World, echo, plain};
use fuyu_api::Failure;
use serde_json::json;
use tokio::task::JoinHandle;

const ID: &str = "@a/echo";
const ECHO: &str = "provides = [\"echo/v1\"]";

async fn busy() -> (World, JoinHandle<Result<Vec<u8>, Failure>>) {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.install(ID, "echo", ECHO).await;
    world.up(ID).await;
    let call = tokio::spawn(world.kernel.call(
        "echo/v1",
        "never",
        b"1".to_vec(),
        Duration::from_secs(300),
    ));
    world.until(|world| world.heard(ID, "never") == 1).await;
    (world, call)
}

fn update(world: &World, version: &str, patience: Patience) -> JoinHandle<Result<Arc<str>, String>> {
    let folder = world.package(ID, version, "echo", ECHO);
    let kernel = Arc::clone(&world.kernel);
    tokio::spawn(async move { kernel.install(folder, false, patience).await })
}

fn present(world: &World, prefix: &str) -> bool {
    fs::read_dir(world.inside("packages/@a/echo"))
        .unwrap()
        .flatten()
        .any(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
}

#[tokio::test(start_paused = true)]
async fn turning_off_or_removing_a_busy_plugin_cancels_the_waiting_update() {
    for why in [Some(Why::User), Some(Why::Revoked { detail: "bad".into() }), None] {
        let (world, call) = busy().await;
        let waiting = update(&world, "2.0.0", Patience::Background);
        world.until(|world| present(world, "2.0.0-")).await;
        assert!(!waiting.is_finished());
        let stop = async {
            match &why {
                Some(why) => world.kernel.turn_off(ID, why.clone()).await,
                None => world.kernel.uninstall(ID, false).await,
            }
        };
        tokio::time::timeout(Duration::from_secs(5), stop).await.unwrap().unwrap();
        assert!(waiting.await.unwrap().is_err());
        assert!(call.await.unwrap().unwrap_err().is(Failure::PEER_GONE));
        assert_eq!(world.fakes.running(ID), 0);
        if why.is_some() {
            assert_eq!(world.kernel.status(ID), Some(Status::Off { why }));
            assert_eq!(world.kernel.plugins()[0].version, "1.0.0");
            assert!(!present(&world, "2.0.0-"));
        } else {
            assert!(world.kernel.plugins().is_empty());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_user_update_can_take_over_from_a_waiting_background_update() {
    let (world, call) = busy().await;
    let waiting = update(&world, "2.0.0", Patience::Background);
    world.until(|world| present(world, "2.0.0-")).await;
    let manual = update(&world, "3.0.0", Patience::User);
    tokio::time::timeout(Duration::from_secs(15), manual).await.unwrap().unwrap().unwrap();
    assert!(waiting.await.unwrap().is_err());
    assert!(call.await.unwrap().unwrap_err().is(Failure::PEER_GONE));
    assert_eq!(world.kernel.plugins()[0].version, "3.0.0");
    assert_eq!(world.kernel.snapshots(ID).len(), 1);
}

#[tokio::test(start_paused = true)]
async fn cleaning_up_after_one_install_spares_the_next_package_in_line() {
    let (world, call) = busy().await;
    let first = update(&world, "2.0.0", Patience::User);
    world.until(|world| present(world, "2.0.0-")).await;
    let second = update(&world, "3.0.0", Patience::User);
    world.until(|world| {
        present(world, "3.0.0-") || fs::read_dir(world.inside("packages/.staging"))
            .unwrap()
            .flatten()
            .any(|entry| entry.path().join("plugin.wasm").is_file())
    }).await;
    assert!(!first.is_finished());
    call.abort();
    first.await.unwrap().unwrap();
    second.await.unwrap().unwrap();
    let plugin = world.kernel.plugins().remove(0);
    assert_eq!(plugin.version, "3.0.0");
    assert!(plugin.folder.join("plugin.wasm").is_file());
    let world = world.again().await;
    world.up(ID).await;
    assert_eq!(world.kernel.plugins()[0].version, "3.0.0");
    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn an_update_reconciles_service_families_hooks_and_replacements_and_restores_the_choice() {
    let world = World::new();
    let other = "@b/echo";
    let old = r#"provides = ["echo/v1", "spare/v1", "same/v1"]
hooks = ["abc"]
points = [{ kind = "island.banner/v2", id = "hi", replaces = "@b/echo/hi", title = { zh = "甲", en = "A" } }]"#;
    let next = r#"provides = ["same/v2", "added/v1"]"#;
    world.fakes.script("old", || {
        plain(&["echo/v1", "spare/v1", "same/v1"], |_, _| Ok(()))
    });
    world.fakes.script("next", || plain(&["same/v2", "added/v1"], |_, _| Ok(())));
    world.install(other, "old", "provides = [\"echo/v1\", \"spare/v1\", \"same/v1\"]").await;
    world.install(ID, "old", old).await;
    world.up(ID).await;
    for key in ["echo", "spare", "same", "@b/echo/hi"] {
        world.kernel.choose(key, ID).unwrap();
    }
    let folder = world.package(ID, "2.0.0", "next", next);
    world.kernel.install(folder, true, Patience::User).await.unwrap();
    let world = world.again().await;
    world.up(ID).await;
    assert_eq!(world.kernel.holders("echo/v1"), [other]);
    assert_eq!(world.kernel.holder("echo/v1"), Holder::Vacant { was: ID.into() });
    assert!(world.kernel.choose("echo/v1", ID).is_err());
    assert!(world.call("echo/v1", "say", json!(1)).await.unwrap_err().is(Failure::NOT_READY));
    assert_eq!(world.kernel.holder("spare/v1"), Holder::Plugin(other.into()));
    assert_eq!(world.kernel.holders("same/v2"), [ID, other]);
    assert_eq!(world.kernel.holders("added/v1"), [ID]);
    assert!(world.kernel.holders("hooks/abc").is_empty());
    assert!(!world.kernel.holders("@b/echo/hi").iter().any(|name| name == ID));

    let before = world.kernel.snapshots(ID).remove(0);
    world.kernel.go_back_to(ID, &before.name).await.unwrap();
    let world = world.again().await;
    for key in ["echo", "spare", "same", "@b/echo/hi"] {
        assert_eq!(world.kernel.holders(key), [ID, other]);
        assert_eq!(world.kernel.holder(key), Holder::Plugin(ID.into()));
    }
    assert_eq!(world.kernel.holders("hooks/abc"), [ID]);
    assert_eq!(world.kernel.holder("added"), Holder::Nobody);
}

#[tokio::test(start_paused = true)]
async fn updating_or_rolling_back_a_faulted_or_broken_plugin_runs_trial_and_restores_data() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.install(ID, "echo", ECHO).await;
    world.up(ID).await;
    let state_file = world.inside("data/@a/echo/state.db");
    fs::write(&state_file, "v1").unwrap();

    let v15 = world.package(ID, "1.5.0", "echo", ECHO);
    world.kernel.install(v15, false, Patience::User).await.unwrap();
    world.up(ID).await;
    fs::write(&state_file, "v15").unwrap();

    let spoiled = state_file.clone();
    world.fakes.script("spoil", move || {
        let spoiled = spoiled.clone();
        plain(&["echo/v1"], move |message, _| {
            if matches!(message, fuyu_api::Inbound::Start(_)) {
                fs::write(&spoiled, "spoiled").unwrap();
                return fake::crash();
            }
            Ok(())
        })
    });

    let fault = Why::Faults { detail: "boom".into() };
    world.kernel.turn_off(ID, fault.clone()).await.unwrap();
    let bad_v2 = world.package(ID, "2.0.0", "spoil", ECHO);
    let err = world.kernel.install(bad_v2.clone(), false, Patience::User).await.unwrap_err();
    assert!(err.contains("old one is back"), "{err}");
    assert_eq!(world.kernel.plugins()[0].version, "1.5.0");
    assert_eq!(fs::read_to_string(&state_file).unwrap(), "v15");
    assert_eq!(world.kernel.status(ID), Some(Status::Off { why: Some(fault.clone()) }));

    let snap = world.kernel.snapshots(ID).remove(0);
    let snap_pkg = world.inside("packages").join(&snap.folder);
    fs::write(snap_pkg.join("plugin.wasm"), "spoil").unwrap();
    let err = world.kernel.go_back_to(ID, &snap.name).await.unwrap_err();
    assert!(err.contains("old one is back"), "{err}");
    assert_eq!(world.kernel.plugins()[0].version, "1.5.0");
    assert_eq!(fs::read_to_string(&state_file).unwrap(), "v15");
    assert_eq!(world.kernel.status(ID), Some(Status::Off { why: Some(fault) }));

    world.kernel.turn_on(ID).await.unwrap();
    world.up(ID).await;
    let current_folder = world.kernel.plugins()[0].folder.clone();
    world.kernel.close().await;
    fs::write(current_folder.join("plugin.toml"), "broken = [").unwrap();
    let world = world.again().await;
    assert!(matches!(world.kernel.status(ID), Some(Status::Broken { .. })));
    let err = world.kernel.install(bad_v2, false, Patience::User).await.unwrap_err();
    assert!(err.contains("old one is back"), "{err}");
    assert_eq!(fs::read_to_string(world.inside("data/@a/echo/state.db")).unwrap(), "v15");
    assert!(matches!(world.kernel.status(ID), Some(Status::Broken { .. })));

    let good_v2 = world.package(ID, "2.0.1", "echo", ECHO);
    world.kernel.install(good_v2, false, Patience::User).await.unwrap();
    world.up(ID).await;
    assert_eq!(world.kernel.plugins()[0].version, "2.0.1");

    let released = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = Arc::clone(&released);
    world
        .kernel
        .system(
            "watch",
            move |_| {
                count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            },
            |_| Ok(()),
        )
        .unwrap();
    world.kernel.turn_off(ID, Why::Faults { detail: "again".into() }).await.unwrap();
    assert_eq!(released.load(std::sync::atomic::Ordering::SeqCst), 1);
    let good_v3 = world.package(ID, "2.0.2", "echo", ECHO);
    world.kernel.install(good_v3, false, Patience::User).await.unwrap();
    world.up(ID).await;
    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
    world.kernel.turn_off(ID, Why::User).await.unwrap();
    assert_eq!(released.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn updating_a_missing_runtime_plugin_to_a_runnable_version_clears_runtime_block() {
    let world = World::new();
    world.fakes.script("echo", echo);
    let node_manifest = format!("runtime = \"node\"\n{ECHO}");
    let v1 = world.package(ID, "1.0.0", "echo", &node_manifest);
    fs::rename(v1.join("plugin.wasm"), v1.join("plugin.mjs")).unwrap();
    world.kernel.install(v1, false, Patience::User).await.unwrap();
    assert!(matches!(world.kernel.status(ID), Some(Status::Broken { .. })));

    let v2 = world.package(ID, "2.0.0", "echo", ECHO);
    world.kernel.install(v2, false, Patience::User).await.unwrap();
    world.up(ID).await;
    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn a_failed_node_trial_waits_for_the_worker_to_exit_before_restoring_data() {
    use std::sync::atomic::Ordering;

    let world = World::new();
    world.fakes.node.store(true, Ordering::SeqCst);
    world.fakes.script("echo", echo);
    let node_manifest = format!("runtime = \"node\"\n{ECHO}");
    let v1 = world.package(ID, "1.0.0", "echo", &node_manifest);
    fs::rename(v1.join("plugin.wasm"), v1.join("plugin.mjs")).unwrap();
    world.kernel.install(v1, false, Patience::User).await.unwrap();
    world.up(ID).await;

    let data_dir = world.inside("data/@a/echo");
    fs::write(data_dir.join("keep.txt"), "good").unwrap();

    let late_file = data_dir.join("worker.lock");
    let waited = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let waited_flag = Arc::clone(&waited);
    let trial_file = late_file.clone();
    let fakes = Arc::clone(&world.fakes);
    world.fakes.script("dies_with_handle", move || {
        let trial_file = trial_file.clone();
        let waited_flag = Arc::clone(&waited_flag);
        let fakes = Arc::clone(&fakes);
        plain(&["echo/v1"], move |message, _| {
            if matches!(message, fuyu_api::Inbound::Start(_)) {
                fs::write(&trial_file, "held").unwrap();
                let release_file = trial_file.clone();
                let waited_flag = Arc::clone(&waited_flag);
                *fake::lock(&fakes.stopping) = Some(Box::pin(async move {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    fs::write(&release_file, "flushed-on-exit").unwrap();
                    waited_flag.store(true, Ordering::SeqCst);
                }));
                return fake::crash();
            }
            Ok(())
        })
    });

    let v2 = world.package(ID, "2.0.0", "dies_with_handle", &node_manifest);
    fs::rename(v2.join("plugin.wasm"), v2.join("plugin.mjs")).unwrap();
    let err = world.kernel.install(v2, false, Patience::User).await.unwrap_err();
    assert!(err.contains("old one is back"), "{err}");
    assert!(waited.load(Ordering::SeqCst));
    assert!(!late_file.exists());
    assert_eq!(fs::read_to_string(data_dir.join("keep.txt")).unwrap(), "good");
    world.up(ID).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn queued_operations_on_an_uninstalled_unit_do_not_clobber_a_reinstalled_plugin() {
    use std::sync::{Mutex, atomic::{AtomicBool, Ordering}};

    let world = World::new();
    world.fakes.script("echo", echo);
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
    let (in_stop_tx, in_stop_rx) = tokio::sync::oneshot::channel();
    *fake::lock(&world.fakes.leaving) = Some(Box::pin(async move {
        let _ = in_stop_tx.send(());
        let _ = stop_rx.await;
    }));
    world.install(ID, "echo", ECHO).await;
    world.up(ID).await;

    let armed = Arc::new(AtomicBool::new(false));
    let (hook_hit_tx, hook_hit_rx) = std::sync::mpsc::channel();
    let (hook_go_tx, hook_go_rx) = std::sync::mpsc::channel();
    let hook_go_rx = Mutex::new(hook_go_rx);
    let armed_hook = Arc::clone(&armed);
    world.kernel.system("watch", |_| {}, move |ctx| {
        ctx.holders_changed(move || {
            if armed_hook.swap(false, Ordering::SeqCst) {
                let _ = hook_hit_tx.send(());
                let _ = fake::lock(&hook_go_rx).recv_timeout(Duration::from_secs(5));
            }
        });
        Ok(())
    }).unwrap();

    let k1 = Arc::clone(&world.kernel);
    let first_uninstall = tokio::spawn(async move { k1.uninstall(ID, false).await });
    tokio::time::timeout(Duration::from_secs(5), in_stop_rx).await.unwrap().unwrap();

    let k2 = Arc::clone(&world.kernel);
    let queued_uninstall = tokio::spawn(async move { k2.uninstall(ID, false).await });
    let k3 = Arc::clone(&world.kernel);
    let queued_turn_on = tokio::spawn(async move { k3.turn_on(ID).await });
    let k4 = Arc::clone(&world.kernel);
    let queued_back = tokio::spawn(async move { k4.go_back_to(ID, "missing").await });
    tokio::time::sleep(Duration::from_millis(30)).await;

    armed.store(true, Ordering::SeqCst);
    let _ = stop_tx.send(());
    tokio::task::spawn_blocking(move || hook_hit_rx.recv_timeout(Duration::from_secs(5)).unwrap())
        .await
        .unwrap();

    let fresh = world.package(ID, "2.0.0", "echo", ECHO);
    world.kernel.install(fresh, false, Patience::User).await.unwrap();
    let _ = hook_go_tx.send(());

    first_uninstall.await.unwrap().unwrap();
    assert!(queued_uninstall.await.unwrap().unwrap_err().contains("was uninstalled"));
    assert!(queued_turn_on.await.unwrap().unwrap_err().contains("was uninstalled"));
    assert!(queued_back.await.unwrap().unwrap_err().contains("was uninstalled"));

    world.up(ID).await;
    assert_eq!(world.kernel.plugins().len(), 1);
    assert_eq!(world.kernel.plugins()[0].version, "2.0.0");
    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
    world.kernel.close().await;
}
