use std::{
    fs,
    path::PathBuf,
    sync::{Arc, atomic::{AtomicBool, Ordering::SeqCst}},
    time::Duration,
};

use app_kernel::{Patience, Status, SwitchReason, SwitchSnapshot, Verdict, Which, Why};
use fuyu_api::PluginRuntime::{self, Node, Rust};
use serde_json::{Value, json};
use tokio::{sync::{Notify, oneshot}, time::timeout};

use super::fake::{World, echo, lock, quiet};

const A: &str = "@a/clock";
const B: &str = "@b/calendar";

fn package(world: &World, id: &str, runtime: PluginRuntime, version: &str, script: &str) -> PathBuf {
    let extra = format!("runtime = \"{}\"", runtime.as_str());
    let folder = world.package(id, version, script, &extra);
    if runtime == Node {
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    folder
}

async fn pair(runtime: PluginRuntime) -> World {
    let world = World::new();
    world.fakes.node.store(true, SeqCst);
    world.fakes.script("original", quiet);
    world.fakes.script("new", quiet);
    for id in [A, B] {
        let folder = package(&world, id, runtime, "1.0.0", "original");
        world.kernel.install(folder, false, Patience::User).await.unwrap();
        world.up(id).await;
    }
    world
}

fn snapshot(world: &World, id: &str) -> SwitchSnapshot {
    world.kernel.plugins_with_switches().into_iter()
        .find_map(|(_, switch)| (switch.id() == id).then_some(switch))
        .unwrap()
}

fn saved(world: &World, id: &str) -> Option<Why> {
    let roster: Value = serde_json::from_slice(&fs::read(world.inside("roster.json")).unwrap()).unwrap();
    let entry = &roster["plugins"][id];
    assert!(entry.is_object() && entry["updating"].is_null());
    serde_json::from_value(entry["off"].clone()).unwrap()
}

fn finished(world: &World) {
    assert_eq!(world.kernel.hunt(), None);
    let saved: Value = serde_json::from_slice(&fs::read(world.inside("hunt.json")).unwrap()).unwrap();
    assert_eq!(saved, json!({"hunt": null}));
}

fn rejected(world: &World, result: Result<Verdict, String>) {
    let error = result.unwrap_err();
    assert!(error.contains("重新排查") && error.contains("Restart"), "{error}");
    finished(world);
}

fn counts(world: &World, id: &str, starts: usize, stops: usize) {
    assert_eq!(world.heard(id, "\"start\""), starts, "{id}");
    assert_eq!(world.heard(id, "\"stop\""), stops, "{id}");
}

async fn running(world: &World, id: &str, starts: usize, stops: usize) {
    world.up(id).await;
    assert_eq!(saved(world, id), None);
    let switch = snapshot(world, id);
    assert!(switch.saved_on() && !switch.hunted() && !switch.paused());
    assert_eq!(world.fakes.running(id), 1);
    counts(world, id, starts, stops);
}

fn off(world: &World, id: &str, why: Why) {
    assert_eq!(saved(world, id), Some(why.clone()));
    assert_eq!(world.kernel.status(id), Some(Status::Off { why: Some(why) }));
    assert_eq!(world.fakes.running(id), 0);
    let switch = snapshot(world, id);
    assert!(!switch.saved_on() && !switch.hunted() && !switch.paused());
}

fn found(world: &World, id: &str, verdict: Verdict) {
    assert_eq!(verdict, Verdict::Found(id.to_owned()));
    finished(world);
    assert_eq!(snapshot(world, id).off(), Some(SwitchReason::Faults));
    off(world, id, saved(world, id).unwrap());
}

async fn split(world: &World) {
    let first = world.kernel.begin_hunt().await.unwrap();
    assert_eq!(first.suspects, [A, B]);
    assert_eq!(first.paused, [A, B]);
    let Verdict::Again(second) = world.kernel.answer_hunt(false).await.unwrap() else { panic!() };
    assert_eq!(second.step, 2);
    assert_eq!(second.suspects, [A, B]);
    assert_eq!(second.paused, [A]);
    assert_eq!(world.kernel.status(A), Some(Status::Off { why: Some(Why::Paused) }));
    world.up(B).await;
}

async fn replace(world: &World, id: &str, runtime: PluginRuntime, version: &str) {
    let before = snapshot(world, id);
    let folder = package(world, id, runtime, version, "new");
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    assert!(!before.same_installation(&snapshot(world, id)));
    if !before.paused() {
        world.up(id).await;
    }
}

#[tokio::test(start_paused = true)]
async fn either_original_can_be_found_and_only_its_stop_debts_are_due() {
    for runtime in [Rust, Node] {
        for (bad, good) in [(A, B), (B, A)] {
            let world = pair(runtime).await;
            split(&world).await;
            counts(&world, A, 1, 1);
            counts(&world, B, 2, 1);
            world.kernel.system("notes", |_| {}, |ctx| {
                ctx.undoes(|_, _, _| Ok(()));
                Ok(())
            }).unwrap();
            let ledger = world.kernel.ledger();
            ledger.owe(bad, "notes", "temporary", false, json!(1)).unwrap();
            ledger.owe(bad, "notes", "persistent", true, json!(2)).unwrap();
            found(&world, bad, world.kernel.answer_hunt(bad == B).await.unwrap());
            assert_eq!(ledger.owed(bad, "notes", "temporary"), None);
            assert_eq!(ledger.owed(bad, "notes", "persistent"), Some(json!(2)));
            let runs = if bad == A { 1 } else { 2 };
            counts(&world, bad, runs, runs);
            running(&world, good, 2, 1).await;
            let world = world.again().await;
            assert_eq!(snapshot(&world, bad).off(), Some(SwitchReason::Faults));
            counts(&world, bad, runs, runs);
            running(&world, good, 3, 2).await;
            world.kernel.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn an_overwrite_or_reinstall_needs_two_fresh_answers_even_for_the_same_version() {
    for runtime in [Rust, Node] {
        for id in [A, B] {
            for reinstall in [false, true] {
                let world = pair(runtime).await;
                split(&world).await;
                if reinstall {
                    world.kernel.uninstall(id, true).await.unwrap();
                    let folder = package(&world, id, runtime, "1.0.0", "new");
                    world.kernel.install(folder, false, Patience::User).await.unwrap();
                    world.up(id).await;
                } else {
                    replace(&world, id, runtime, "1.0.0").await;
                }
                let current = snapshot(&world, id);
                let roster = fs::read(world.inside("roster.json")).unwrap();
                let ledger = world.kernel.ledger();
                world.kernel.system("notes", |_| {}, |ctx| {
                    ctx.undoes(|_, _, _| Ok(()));
                    Ok(())
                }).unwrap();
                ledger.owe(id, "notes", "new", false, json!(1)).unwrap();
                rejected(&world, world.kernel.answer_hunt(id == B).await);
                assert_eq!(ledger.owed(id, "notes", "new"), Some(json!(1)));
                assert_eq!(fs::read(world.inside("roster.json")).unwrap(), roster);
                assert!(snapshot(&world, id).same_installation(&current));
                running(&world, A, 2, 1).await;
                let b_runs = if id == B { 3 } else { 2 };
                running(&world, B, b_runs, b_runs - 1).await;
                split(&world).await;
                found(&world, id, world.kernel.answer_hunt(id == B).await.unwrap());
                if id == A {
                    counts(&world, A, 2, 2);
                    running(&world, B, 3, 2).await;
                } else {
                    counts(&world, B, 4, 4);
                    running(&world, A, 3, 2).await;
                }
                world.kernel.close().await;
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_missing_or_changed_participant_is_not_evidence_against_its_peer() {
    for runtime in [Rust, Node] {
        let world = pair(runtime).await;
        world.kernel.begin_hunt().await.unwrap();
        world.kernel.uninstall(B, true).await.unwrap();
        rejected(&world, world.kernel.answer_hunt(false).await);
        running(&world, A, 2, 1).await;
        assert!(world.kernel.status(B).is_none());
        counts(&world, B, 1, 1);
        world.kernel.close().await;

        let world = pair(runtime).await;
        split(&world).await;
        replace(&world, B, runtime, "2.0.0").await;
        rejected(&world, world.kernel.answer_hunt(false).await);
        running(&world, A, 2, 1).await;
        running(&world, B, 3, 2).await;
        world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_later_split_never_pauses_the_replacement_as_if_it_were_the_original() {
    const C: &str = "@c/notes";
    const D: &str = "@d/list";
    for runtime in [Rust, Node] {
        let world = pair(runtime).await;
        for id in [C, D] {
            let folder = package(&world, id, runtime, "1.0.0", "original");
            world.kernel.install(folder, false, Patience::User).await.unwrap();
            world.up(id).await;
        }
        world.kernel.begin_hunt().await.unwrap();
        let Verdict::Again(hunt) = world.kernel.answer_hunt(false).await.unwrap() else { panic!() };
        assert_eq!(hunt.paused, [A, B]);
        for id in [C, D] {
            running(&world, id, 2, 1).await;
        }
        replace(&world, C, runtime, "1.0.0").await;
        rejected(&world, world.kernel.answer_hunt(true).await);
        running(&world, C, 3, 2).await;
        for id in [A, B, D] {
            running(&world, id, 2, 1).await;
        }
        world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_disable_or_revocation_is_preserved_without_a_second_stop_or_a_finding() {
    for runtime in [Rust, Node] {
        for id in [A, B] {
            for why in [Why::User, Why::Revoked { detail: "withdrawn".into() }] {
                let world = pair(runtime).await;
                split(&world).await;
                world.kernel.turn_off(id, why.clone()).await.unwrap();
                let before = fs::read(world.inside("roster.json")).unwrap();
                rejected(&world, world.kernel.answer_hunt(id == B).await);
                assert_eq!(fs::read(world.inside("roster.json")).unwrap(), before);
                let runs = if id == A { 1 } else { 2 };
                off(&world, id, why.clone());
                counts(&world, id, runs, runs);
                running(&world, if id == A { B } else { A }, 2, 1).await;
                let world = world.again().await;
                off(&world, id, why);
                counts(&world, id, runs, runs);
                world.kernel.close().await;
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_replacement_holding_the_gate_can_finish_before_the_answer_without_being_stopped() {
    for runtime in [Rust, Node] {
        for id in [A, B] {
            let world = pair(runtime).await;
            split(&world).await;
            let original = snapshot(&world, id);
            let folder = package(&world, id, runtime, "1.0.0", "new");
            let (entered, waiting) = oneshot::channel();
            let (release, proceed) = oneshot::channel();
            *lock(&world.fakes.stopping) = Some(Box::pin(async move {
                entered.send(()).unwrap();
                proceed.await.unwrap();
            }));
            let kernel = Arc::clone(&world.kernel);
            let source = folder.clone();
            let update = tokio::spawn(async move {
                kernel.install(source, false, Patience::Background).await
            });
            timeout(Duration::from_secs(5), waiting).await.unwrap().unwrap();
            assert!(original.same_installation(&snapshot(&world, id)));
            let mut answer = std::pin::pin!(world.kernel.answer_hunt(id == B));
            assert!(timeout(Duration::from_millis(1), &mut answer).await.is_err());
            assert_eq!(saved(&world, id), None);
            assert!(!update.is_finished());
            release.send(()).unwrap();
            update.await.unwrap().unwrap();
            rejected(&world, answer.await);
            assert!(!original.same_installation(&snapshot(&world, id)));
            running(&world, A, 2, 1).await;
            let b_runs = if id == B { 3 } else { 2 };
            running(&world, B, b_runs, b_runs - 1).await;
            assert!(world.kernel.launched().is_copy_of(id, &folder));
            assert!(world.kernel.prepare_backup().await.unwrap().is_some());
            world.kernel.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_search_answer_does_not_cancel_a_background_update_waiting_for_an_active_call() {
    for runtime in [Rust, Node] {
        let world = World::new();
        world.fakes.node.store(true, SeqCst);
        world.fakes.script("echo", echo);
        world.fakes.script("new", quiet);
        world.fakes.script("original", quiet);
        let first = package(&world, A, runtime, "1.0.0", "original");
        world.kernel.install(first, false, Patience::User).await.unwrap();
        world.up(A).await;
        let extra = format!("runtime = \"{}\"\nprovides = [\"echo/v1\"]", runtime.as_str());
        let folder = world.package(B, "1.0.0", "echo", &extra);
        if runtime == Node {
            fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        }
        world.kernel.install(folder, false, Patience::User).await.unwrap();
        world.up(B).await;
        split(&world).await;
        let call = tokio::spawn(world.kernel.call(
            "echo/v1", "never", b"1".to_vec(), Duration::from_secs(300),
        ));
        world.until(|world| world.heard(B, "never") == 1).await;
        let folder = package(&world, B, runtime, "2.0.0", "new");
        let kernel = Arc::clone(&world.kernel);
        let update = tokio::spawn(async move {
            kernel.install(folder, false, Patience::Background).await
        });
        world.until(|world| {
            fs::read_dir(world.inside("packages").join(B)).unwrap().flatten()
                .any(|entry| entry.file_name().to_string_lossy().starts_with("2.0.0-"))
        }).await;
        let mut answer = std::pin::pin!(world.kernel.answer_hunt(true));
        assert!(timeout(Duration::from_millis(1), &mut answer).await.is_err());
        assert!(!update.is_finished());
        call.abort();
        assert!(call.await.unwrap_err().is_cancelled());
        update.await.unwrap().unwrap();
        rejected(&world, answer.await);
        running(&world, A, 2, 1).await;
        running(&world, B, 3, 2).await;
        world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn waiting_for_a_failed_trial_can_still_find_the_rolled_back_original() {
    for runtime in [Rust, Node] {
        let world = pair(runtime).await;
        split(&world).await;
        let original = snapshot(&world, B);
        let trying = Arc::new(Notify::new());
        let seen = Arc::clone(&trying);
        world.fakes.script("silent", move || {
            let seen = Arc::clone(&seen);
            Box::new(move |message, _| {
                if matches!(message, fuyu_api::Inbound::Start(_)) {
                    seen.notify_one();
                }
                Ok(())
            })
        });
        let folder = package(&world, B, runtime, "2.0.0", "silent");
        let kernel = Arc::clone(&world.kernel);
        let update = tokio::spawn(async move { kernel.install(folder, false, Patience::User).await });
        timeout(Duration::from_secs(5), trying.notified()).await.unwrap();
        assert!(snapshot(&world, B).update_pending());
        counts(&world, B, 3, 2);
        let verdict = timeout(Duration::from_secs(30), world.kernel.answer_hunt(true)).await.unwrap();
        assert!(update.await.unwrap().unwrap_err().contains("old one is back"));
        found(&world, B, verdict.unwrap());
        assert!(original.same_installation(&snapshot(&world, B)));
        running(&world, A, 2, 1).await;
        assert!(world.kernel.prepare_backup().await.unwrap().is_some());
        world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_first_answer_after_restart_checks_both_paused_and_resumed_installations() {
    for runtime in [Rust, Node] {
        for changed in [None, Some(A), Some(B)] {
            let world = pair(runtime).await;
            split(&world).await;
            let world = world.again().await;
            world.up(B).await;
            counts(&world, A, 1, 1);
            counts(&world, B, 3, 2);
            if let Some(id) = changed {
                replace(&world, id, runtime, "1.0.0").await;
                rejected(&world, world.kernel.answer_hunt(id == B).await);
                let b_runs = if id == B { 4 } else { 3 };
                running(&world, B, b_runs, b_runs - 1).await;
            } else {
                found(&world, B, world.kernel.answer_hunt(true).await.unwrap());
                counts(&world, B, 3, 3);
            }
            running(&world, A, 2, 1).await;
            let world = world.again().await;
            finished(&world);
            running(&world, A, 3, 2).await;
            if changed.is_none() {
                assert_eq!(snapshot(&world, B).off(), Some(SwitchReason::Faults));
                counts(&world, B, 3, 3);
            } else {
                let b_runs = if changed == Some(B) { 5 } else { 4 };
                running(&world, B, b_runs, b_runs - 1).await;
            }
            world.kernel.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn restoring_the_same_folder_after_acceptance_does_not_restore_the_old_verdict() {
    for runtime in [Rust, Node] {
        let world = pair(runtime).await;
        split(&world).await;
        let world = world.again().await;
        world.up(B).await;
        let first = snapshot(&world, B);
        let before = fs::read(world.inside("roster.json")).unwrap();
        replace(&world, B, runtime, "2.0.0").await;
        let backup = world.kernel.snapshots(B).pop().unwrap();
        world.kernel.go_back_to(B, &backup.name).await.unwrap();
        world.up(B).await;
        assert_eq!(fs::read(world.inside("roster.json")).unwrap(), before);
        assert!(!first.same_installation(&snapshot(&world, B)));
        rejected(&world, world.kernel.answer_hunt(true).await);
        running(&world, A, 2, 1).await;
        running(&world, B, 5, 4).await;
        world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn invalidation_does_not_override_safe_mode_or_a_pending_cleanup() {
    for runtime in [Rust, Node] {
        let world = pair(runtime).await;
        world.kernel.begin_hunt().await.unwrap();
        let world = world.again_with(Which::Nothing).await;
        replace(&world, A, runtime, "2.0.0").await;
        rejected(&world, world.kernel.answer_hunt(false).await);
        for id in [A, B] {
            assert_eq!(saved(&world, id), None);
            assert_eq!(world.kernel.status(id), Some(Status::Off { why: Some(Why::Paused) }));
            counts(&world, id, 1, 1);
        }
        let world = world.again().await;
        for id in [A, B] {
            running(&world, id, 2, 1).await;
        }
        world.kernel.close().await;

        let world = pair(runtime).await;
        let blocked = Arc::new(AtomicBool::new(true));
        let pending = Arc::clone(&blocked);
        world.kernel.system_with_result("timer", move |id| {
            if id == A && pending.load(SeqCst) { Err("cleanup pending".into()) } else { Ok(()) }
        }, |_| Ok(())).unwrap();
        assert!(world.kernel.begin_hunt().await.unwrap_err().contains("cleanup pending"));
        replace(&world, B, runtime, "2.0.0").await;
        assert!(world.kernel.answer_hunt(false).await.unwrap_err().contains("cleanup pending"));
        finished(&world);
        assert_eq!(saved(&world, A), None);
        assert!(snapshot(&world, A).paused());
        counts(&world, A, 1, 1);
        running(&world, B, 2, 1).await;
        blocked.store(false, SeqCst);
        running(&world, A, 2, 1).await;
        world.kernel.end_hunt().await.unwrap();
        counts(&world, A, 2, 1);
        counts(&world, B, 2, 1);
        world.kernel.close().await;
    }
}
