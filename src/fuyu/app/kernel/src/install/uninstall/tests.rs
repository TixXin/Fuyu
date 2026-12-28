use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
    time::Duration,
};

use fuyu_api::PluginRuntime::{self, Node, Rust};
use serde_json::{Value, json};
use tokio::{sync::oneshot, time::timeout};

use crate::{
    News, Patience, Refusal, Status,
    SwitchError::{self, Busy, Conflict, NotInstalled, ReleaseFailed, SaveFailed, Unavailable},
    SwitchSnapshot, Why,
    fake::{World, quiet},
    lock,
};

const ID: &str = "@north/clock";
const WAIT: Duration = Duration::from_secs(5);

fn package(world: &World, id: &str, runtime: PluginRuntime, script: &str) -> PathBuf {
    world.fakes.script(script, quiet);
    let more = format!(r#"runtime = "{}""#, runtime.as_str());
    let folder = world.package(id, "1.0.0", script, &more);
    if runtime == Node {
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    folder
}

async fn install(world: &World, id: &str, runtime: PluginRuntime, script: &str) {
    world.fakes.node.store(true, SeqCst);
    let folder = package(world, id, runtime, script);
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(id).await;
}

async fn running(runtime: PluginRuntime) -> World {
    let world = World::new();
    install(&world, ID, runtime, "first").await;
    world
}

fn snapshot(world: &World) -> SwitchSnapshot {
    world.kernel.plugins_with_switches().into_iter()
        .find_map(|(plugin, snapshot)| (&*plugin.id == ID).then_some(snapshot))
        .unwrap()
}

fn markers(world: &World) -> [PathBuf; 3] {
    let shared = &world.kernel.0;
    [
        shared.data(ID).join("notes"),
        shared.kept(ID, "settings.json"),
        shared.snapshots(ID).join("saved"),
    ]
}

struct Watch {
    stops: usize,
    roster: Vec<u8>,
    closed: Arc<AtomicUsize>,
    forgotten: Arc<AtomicUsize>,
    undone: Arc<AtomicUsize>,
}

impl Watch {
    fn new(world: &World) -> Self {
        let watch = Self {
            stops: world.heard(ID, "\"stop\""),
            roster: fs::read(world.inside("roster.json")).unwrap(),
            closed: Arc::default(),
            forgotten: Arc::default(),
            undone: Arc::default(),
        };
        let closed = Arc::clone(&watch.closed);
        let forgotten = Arc::clone(&watch.forgotten);
        let undone = Arc::clone(&watch.undone);
        world.kernel.system("notes", |_| {}, move |ctx| {
            ctx.close_files(move |_| {
                closed.fetch_add(1, SeqCst);
            });
            ctx.forget(move |_| {
                forgotten.fetch_add(1, SeqCst);
                Ok(())
            });
            ctx.undoes(move |_, _, _| {
                undone.fetch_add(1, SeqCst);
                Ok(())
            });
            Ok(())
        }).unwrap();
        world.kernel.ledger().owe(ID, "notes", "selection", true, json!(1)).unwrap();
        world.kernel.set_key(ID, "open", Some("F9")).unwrap();
        for path in markers(world) {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"{}").unwrap();
        }
        lock(&world.news).clear();
        watch
    }

    fn counts(&self, world: &World) -> (usize, usize, usize) {
        let stops = world.heard(ID, "\"stop\"") - self.stops;
        let changes = lock(&world.news).iter().filter(|n| matches!(n, News::Plugins)).count();
        (stops, changes, self.forgotten.load(SeqCst))
    }

    fn data(world: &World, keep: bool) {
        for path in markers(world) {
            if keep {
                assert_eq!(fs::read(path).unwrap(), b"{}");
            } else {
                assert!(!path.exists());
            }
        }
        let keys: Value = serde_json::from_slice(&fs::read(world.inside("keys.json")).unwrap()).unwrap();
        assert_eq!(keys["keys"][ID]["open"] == "F9", keep);
    }

    fn untouched(&self, world: &World) {
        assert_eq!(self.counts(world), (0, 0, 0));
        assert_eq!(self.closed.load(SeqCst), 0);
        assert_eq!(self.undone.load(SeqCst), 0);
        assert_eq!(world.kernel.ledger().left(), 1);
        assert_eq!(fs::read(world.inside("roster.json")).unwrap(), self.roster);
        assert!(world.kernel.0.packages().join(ID).is_dir());
        let stopped = |n: &News| matches!(n, News::Status { status: Status::Off { .. }, .. });
        assert!(!lock(&world.news).iter().any(stopped));
        Self::data(world, true);
    }

    fn removed(&self, world: &World, stops: usize, keep: bool) {
        assert_eq!(self.counts(world), (stops, 1, usize::from(!keep)));
        assert_eq!(self.closed.load(SeqCst), 1);
        assert_eq!(self.undone.load(SeqCst), 1);
        assert_eq!(world.kernel.ledger().left(), 0);
        assert_eq!(world.kernel.status(ID), None);
        assert_eq!(world.fakes.running(ID), 0);
        assert!(!world.kernel.0.packages().join(ID).exists());
        assert!(!world.kernel.plugins().iter().any(|p| &*p.id == ID));
        let bytes = fs::read(world.inside("roster.json")).unwrap();
        let roster: Value = serde_json::from_slice(&bytes).unwrap();
        assert!(roster["plugins"].get(ID).is_none());
        Self::data(world, keep);
    }
}

async fn refused(world: &World, expected: &SwitchSnapshot, why: SwitchError) {
    for keep in [true, false] {
        let work = world.kernel.uninstall_checked(expected, keep);
        assert_eq!(timeout(WAIT, work).await.unwrap(), Err(why));
    }
}

#[tokio::test]
async fn only_the_confirmed_card_is_removed_once_with_its_data_choice() {
    for (runtime, other) in [(Rust, Node), (Node, Rust)] {
        for keep in [true, false] {
            let world = running(runtime).await;
            let namesake = "@south/clock";
            install(&world, namesake, other, "other").await;
            let first = snapshot(&world);
            let second = snapshot(&world);
            let watch = Watch::new(&world);
            assert_eq!(world.kernel.uninstall_checked(&first, keep).await, Ok(()));
            refused(&world, &second, NotInstalled).await;
            watch.removed(&world, 1, keep);
            assert_eq!(world.fakes.running(namesake), 1);
            assert_eq!(world.kernel.plugins()[0].runtime, other);
            world.kernel.close().await;
        }
    }
}

#[tokio::test]
async fn same_version_replacements_and_reinstalls_leave_the_new_package_running() {
    for (from, to) in [(Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust)] {
        let world = running(from).await;
        let first = snapshot(&world);
        install(&world, ID, to, "second").await;
        let second = snapshot(&world);
        assert!(!first.same_installation(&second));
        let gate = lock(&world.kernel.0.book).units[ID].gate.clone();
        let (held, cancel) = gate.background().await.unwrap();
        refused(&world, &first, Conflict).await;
        assert!(!cancel.unwrap().has_changed().unwrap());
        drop(held);
        refused(&world, &first, Conflict).await;
        assert_eq!(world.fakes.running(ID), 1);

        world.kernel.uninstall(ID, true).await.unwrap();
        install(&world, ID, to, "third").await;
        let watch = Watch::new(&world);
        refused(&world, &first, Conflict).await;
        refused(&world, &second, Conflict).await;
        watch.untouched(&world);
        assert_eq!(world.fakes.running(ID), 1);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn going_back_to_the_same_folder_does_not_restore_old_consent() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let old = snapshot(&world);
        let original = world.kernel.plugins().pop().unwrap();
        install(&world, ID, runtime, "second").await;
        let copy = world.kernel.snapshots(ID).pop().unwrap();
        world.kernel.go_back_to(ID, &copy.name).await.unwrap();
        world.up(ID).await;
        let back = world.kernel.plugins().pop().unwrap();
        assert_eq!(original.folder, back.folder);
        assert_eq!(original.since, back.since);
        let watch = Watch::new(&world);
        refused(&world, &old, Conflict).await;
        watch.untouched(&world);
        let current = snapshot(&world);
        assert_eq!(world.kernel.uninstall_checked(&current, true).await, Ok(()));
        watch.removed(&world, 1, true);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn a_failed_trial_that_keeps_the_original_package_does_not_revoke_consent() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let original = snapshot(&world);
        let candidate = package(&world, ID, runtime, "trial");
        lock(&world.fakes.refuse).push(Refusal::Failed("trial".into()));
        assert!(world.kernel.install(candidate, false, Patience::User).await.is_err());
        world.up(ID).await;
        assert_eq!(world.fakes.launches.load(SeqCst), 3);
        assert!(original.same_installation(&snapshot(&world)));
        let watch = Watch::new(&world);
        assert_eq!(world.kernel.uninstall_checked(&original, false).await, Ok(()));
        watch.removed(&world, 1, false);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn a_queued_worker_cannot_follow_an_identical_package_into_the_same_unit() {
    for keep in [true, false] {
        let world = running(Node).await;
        let watch = Watch::new(&world);
        let old = snapshot(&world);
        let work = world.kernel.uninstall_checked(&old, keep);
        tokio::pin!(work);
        tokio::select! {
            biased;
            result = &mut work => panic!("工作尚未调度就结束了 {result:?}"),
            () = std::future::ready(()) => {}
        }
        {
            let mut book = lock(&world.kernel.0.book);
            let package = book.packages.get_mut(ID).unwrap();
            *package = Arc::new((**package).clone());
        }
        assert_eq!(work.await, Err(Conflict));
        assert_eq!(world.fakes.running(ID), 1);
        watch.untouched(&world);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn backup_background_update_and_pending_restore_cannot_be_interrupted() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let shared = &world.kernel.0;
        let first = snapshot(&world);
        let watch = Watch::new(&world);
        let backup = shared.changes.try_write().unwrap();
        refused(&world, &first, Busy).await;
        drop(backup);
        let unit = lock(&shared.book).units[ID].clone();
        let (held, cancel) = unit.gate.background().await.unwrap();
        refused(&world, &first, Busy).await;
        assert!(!cancel.unwrap().has_changed().unwrap());
        assert!(shared.changes.try_write().is_ok());
        drop(held);

        *lock(&unit.status) = Status::Updating;
        let updating = snapshot(&world);
        refused(&world, &first, Busy).await;
        *lock(&unit.status) = Status::Running;
        refused(&world, &updating, Busy).await;
        lock(&shared.book).roster.plugins.get_mut(ID).unwrap().updating = Some("copy".into());
        let restoring = snapshot(&world);
        refused(&world, &first, Busy).await;
        lock(&shared.book).roster.plugins.get_mut(ID).unwrap().updating = None;
        refused(&world, &restoring, Busy).await;
        watch.untouched(&world);
        assert_eq!(world.fakes.running(ID), 1);
        world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn disable_and_idle_change_the_state_but_not_the_installation() {
    for runtime in [Rust, Node] {
        for disable in [true, false] {
            let world = running(runtime).await;
            let original = snapshot(&world);
            if disable {
                world.kernel.turn_off(ID, Why::User).await.unwrap();
            } else {
                world.until(|w| w.kernel.status(ID) == Some(Status::Idle)).await;
            }
            assert_eq!(world.fakes.running(ID), 0);
            assert!(original.same_installation(&snapshot(&world)));
            let watch = Watch::new(&world);
            assert_eq!(world.kernel.uninstall_checked(&original, disable).await, Ok(()));
            watch.removed(&world, 0, disable);
            world.kernel.close().await;
        }
    }
}

#[tokio::test]
async fn unreadable_packages_can_be_removed_only_with_a_matching_broken_installation() {
    for runtime in [Rust, Node] {
        for keep in [true, false] {
            let world = running(runtime).await;
            let old = snapshot(&world);
            let manifest = world.kernel.plugins()[0].folder.join("plugin.toml");
            if keep {
                fs::remove_file(&manifest).unwrap();
            } else {
                fs::write(&manifest, "invalid").unwrap();
            }
            let world = world.again().await;
            let broken = snapshot(&world);
            assert!(world.kernel.plugins()[0].manifest.is_none());
            assert!(matches!(world.kernel.status(ID), Some(Status::Broken { .. })));
            let watch = Watch::new(&world);
            refused(&world, &old, Conflict).await;
            let status = lock(&world.kernel.0.book).units[ID].status.clone();
            let prior = std::mem::replace(&mut *lock(&status), Status::Off { why: None });
            let preparing = snapshot(&world);
            refused(&world, &broken, Unavailable).await;
            *lock(&status) = prior;
            refused(&world, &preparing, Unavailable).await;
            watch.untouched(&world);
            assert_eq!(world.kernel.uninstall_checked(&broken, keep).await, Ok(()));
            watch.removed(&world, 0, keep);
            world.kernel.close().await;
        }
    }
}

#[tokio::test]
async fn a_repaired_manifest_revokes_the_broken_card_even_if_its_channel_is_unchanged() {
    let world = running(Node).await;
    let path = world.kernel.plugins()[0].folder.join("plugin.toml");
    let saved = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    let world = world.again().await;
    let broken = snapshot(&world);
    assert!(world.kernel.plugins()[0].manifest.is_none());
    fs::write(path, saved).unwrap();
    world.kernel.turn_on(ID).await.unwrap();
    world.up(ID).await;
    let watch = Watch::new(&world);
    refused(&world, &broken, Conflict).await;
    watch.untouched(&world);
    assert_eq!(world.fakes.running(ID), 1);
    world.kernel.close().await;
}

#[tokio::test]
async fn only_the_legacy_clear_path_can_abandon_an_unrecoverable_update() {
    let world = running(Rust).await;
    {
        let mut book = lock(&world.kernel.0.book);
        book.roster.plugins.get_mut(ID).unwrap().updating = Some("missing".into());
        book.roster.save().unwrap();
    }
    let world = world.again().await;
    assert!(matches!(world.kernel.status(ID), Some(Status::Broken { .. })));
    let watch = Watch::new(&world);
    refused(&world, &snapshot(&world), Busy).await;
    assert!(world.kernel.uninstall(ID, true).await.is_err());
    watch.untouched(&world);
    world.kernel.uninstall(ID, false).await.unwrap();
    watch.removed(&world, 0, false);
    world.kernel.close().await;
}

#[tokio::test]
async fn an_absent_unit_closed_channel_or_invalid_record_never_authorizes_removal() {
    let world = running(Rust).await;
    let book = &world.kernel.0.book;
    let original = snapshot(&world);
    let watch = Watch::new(&world);
    let unit = lock(book).units.remove(ID).unwrap();
    let missing = snapshot(&world);
    refused(&world, &original, Unavailable).await;
    assert!(world.kernel.status(ID).is_none());
    lock(book).units.insert(ID.into(), unit);
    refused(&world, &missing, Unavailable).await;

    let gate = std::mem::take(&mut lock(book).units.get_mut(ID).unwrap().gate);
    refused(&world, &original, Conflict).await;
    lock(book).units.get_mut(ID).unwrap().gate = gate;
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let sender = std::mem::replace(&mut lock(book).units.get_mut(ID).unwrap().tx, tx);
    refused(&world, &original, Conflict).await;
    drop(rx);
    refused(&world, &snapshot(&world), Unavailable).await;
    lock(book).units.get_mut(ID).unwrap().tx = sender;
    let folder = std::mem::take(&mut lock(book).roster.plugins.get_mut(ID).unwrap().folder);
    refused(&world, &snapshot(&world), Unavailable).await;
    lock(book).roster.plugins.get_mut(ID).unwrap().folder = folder;
    watch.untouched(&world);
    world.kernel.close().await;
}

#[tokio::test]
async fn losing_the_caller_after_stop_does_not_release_the_locks_or_cancel_cleanup() {
    for keep in [true, false] {
        let world = running(Node).await;
        let watch = Watch::new(&world);
        let gate = lock(&world.kernel.0.book).units[ID].gate.clone();
        let (stopping, seen) = oneshot::channel();
        let (resume, wait) = oneshot::channel();
        *lock(&world.fakes.stopping) = Some(Box::pin(async move {
            let _ = stopping.send(());
            let _ = wait.await;
        }));
        let kernel = Arc::clone(&world.kernel);
        let expected = snapshot(&world);
        let other = expected.clone();
        let caller = tokio::spawn(async move { kernel.uninstall_checked(&expected, keep).await });
        timeout(WAIT, seen).await.unwrap().unwrap();
        caller.abort();
        assert!(caller.await.unwrap_err().is_cancelled());
        assert!(gate.serial.try_lock().is_err());
        assert!(world.kernel.0.changes.try_write().is_err());
        refused(&world, &other, Busy).await;
        assert_eq!(watch.counts(&world), (1, 0, 0));
        resume.send(()).unwrap();
        world.until(|w| watch.counts(w).1 == 1).await;
        watch.removed(&world, 1, keep);
        assert!(gate.serial.try_lock().is_ok());
        assert!(world.kernel.0.changes.try_write().is_ok());
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn release_and_roster_failures_are_not_reported_as_a_stale_request() {
    for fail_save in [true, false] {
        let world = running(Rust).await;
        let watch = Watch::new(&world);
        let expected = snapshot(&world);
        let failure = if fail_save {
            let roster = world.inside("roster.json");
            fs::remove_file(&roster).unwrap();
            fs::create_dir(roster).unwrap();
            SaveFailed
        } else {
            world.kernel.system_with_result("timer", |_| Err("busy".into()), |_| Ok(())).unwrap();
            ReleaseFailed
        };
        assert_eq!(world.kernel.uninstall_checked(&expected, false).await, Err(failure));
        assert_eq!(watch.counts(&world), (1, 0, 0));
        assert_eq!(world.kernel.plugins().len(), 1);
        Watch::data(&world, true);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn stale_confirmation_never_retries_cleanup_after_the_roster_was_removed() {
    let world = running(Node).await;
    let attempts = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&attempts);
    world.kernel.system("interrupted", |_| {}, move |ctx| {
        ctx.forget(move |_| {
            assert_ne!(count.fetch_add(1, SeqCst), 0, "模拟首次清理被打断");
            Ok(())
        });
        Ok(())
    }).unwrap();
    let watch = Watch::new(&world);
    let expected = snapshot(&world);
    assert_eq!(world.kernel.uninstall_checked(&expected, false).await, Err(ReleaseFailed));
    assert!(lock(&world.kernel.0.systems).forgetting(ID));
    refused(&world, &expected, NotInstalled).await;
    watch.removed(&world, 1, false);
    assert_eq!(attempts.load(SeqCst), 1);
    world.kernel.uninstall(ID, false).await.unwrap();
    assert_eq!(attempts.load(SeqCst), 2);
    assert!(!lock(&world.kernel.0.systems).forgetting(ID));
    world.kernel.close().await;
}

#[tokio::test]
async fn keeping_data_reports_write_failures_only_for_the_confirmed_plugin() {
    for blocked in [ID, "@south/clock"] {
        let world = running(Rust).await;
        let expected = snapshot(&world);
        let watch = Watch::new(&world);
        let shared = &world.kernel.0;
        let path = shared.kept(blocked, "state.json");
        fs::create_dir_all(&path).unwrap();
        shared.store.put(path, b"{}".to_vec());
        let result = world.kernel.uninstall_checked(&expected, true).await;
        assert_eq!(result, if blocked == ID { Err(SaveFailed) } else { Ok(()) });
        watch.removed(&world, 1, true);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn leftover_files_are_reported_without_changing_legacy_best_effort_cleanup() {
    for checked in [true, false] {
        let world = running(Rust).await;
        let expected = snapshot(&world);
        fs::write(world.kernel.0.trash(), "blocked").unwrap();
        if checked {
            assert_eq!(world.kernel.uninstall_checked(&expected, true).await, Err(ReleaseFailed));
        } else {
            world.kernel.uninstall(ID, true).await.unwrap();
        }
        assert!(world.kernel.plugins().is_empty());
        assert!(world.kernel.0.packages().join(ID).is_dir());
        assert!(world.trouble("left behind"));
        world.kernel.close().await;
    }
}
