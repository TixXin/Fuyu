use std::sync::{Arc, Mutex};

use fuyu_api::{Inbound, PluginRuntime::{self, Node, Rust}, Point, Surface, raw, view::Action};
use tokio::{sync::oneshot, time::{Duration, Instant, advance}};

use crate::{Kernel, Package, PluginRecord, PluginState, Running, Why, lock};
use crate::unit::{Msg, Phase, Status, Unit, pump::tests::setup};

mod admit;

fn selected(kernel: &Kernel, unit: &Unit) -> PluginState {
    let Some(PluginRecord::Installed(state)) = kernel.plugin_states().remove(&*unit.id) else { panic!() };
    state
}

fn surface() -> Surface {
    Surface::new(Point::Collapsed, "progress").with_instance(Some("one#two".into()))
}

fn press(kernel: &Kernel, unit: &Unit, selected: &PluginState) -> bool {
    kernel.press_trail(&unit.id, selected, surface(), Action::of(&false))
}

fn another(unit: &Unit, runtime: PluginRuntime, version: &str) -> Arc<Package> {
    let mut package = unit.package.as_deref().unwrap().clone();
    let manifest = Arc::make_mut(&mut package.manifest);
    manifest.runtime = runtime;
    manifest.version = version.into();
    Arc::new(package)
}

fn install(unit: &Unit, package: Arc<Package>) {
    let mut book = lock(&unit.shared.book);
    let entry = book.roster.plugins.get_mut(&*unit.id).unwrap();
    entry.runtime = package.manifest.runtime;
    entry.version.clone_from(&package.manifest.version);
    book.packages.insert(unit.id.clone(), package);
}

#[derive(Default)]
struct Recorder(Mutex<Vec<(Surface, Action)>>);

impl Running for Recorder {
    fn stop(&self) {}

    fn turn(&self, _: u32, batch: Vec<u8>) {
        for message in serde_json::from_slice::<Vec<Inbound>>(&batch).unwrap() {
            if let Inbound::Act { surface, act, .. } = message {
                lock(&self.0).push((surface, act.action));
            }
        }
    }
}

fn running(unit: &mut Unit) -> Arc<Recorder> {
    let recorder = Arc::new(Recorder::default());
    unit.phase = Phase::Running;
    unit.show(Status::Running);
    unit.copy = Some(recorder.clone());
    recorder
}

#[tokio::test]
async fn rest_in_the_mailbox_precedes_a_release_that_still_sees_the_old_package() {
    for (before, after) in [(Rust, Node), (Node, Rust), (Rust, Rust), (Node, Node)] {
        let (k, mut u, mut rx) = setup(before);
        let old = running(&mut u);
        let owner = selected(&k, &u);
        let (done, rested) = oneshot::channel();
        assert!(k.0.send(&u.id, Msg::Rest { patience: None, done }));
        assert!(k.accepts_ui_requests(&u.id) && press(&k, &u, &owner));
        u.hear(rx.try_recv().unwrap()).await;
        u.tick().await;
        u.pump();
        assert!(matches!(u.phase, Phase::Stopping { .. }) && u.queue.is_empty());
        u.hear(rx.try_recv().unwrap()).await;
        assert!(u.queue.is_empty() && u.user_at.is_none() && u.unopened);
        u.stopped_with(Ok(raw(&()).unwrap())).await;
        assert!(rested.await.unwrap().is_none());
        let replacement = another(&u, after, "1");
        u.package = Some(replacement.clone());
        let new = running(&mut u);
        u.held = Some(Default::default());
        install(&u, replacement);
        u.accept();
        u.pump();
        assert!(!press(&k, &u, &owner));
        assert!(lock(&old.0).is_empty() && lock(&new.0).is_empty() && rx.is_empty());
        assert!(press(&k, &u, &selected(&k, &u)));
        u.hear(rx.try_recv().unwrap()).await;
        u.pump();
        assert_eq!(*lock(&new.0), [(surface(), Action::of(&false))]);
    }
}

#[tokio::test]
async fn a_replaced_registration_or_copy_rejects_input_at_receipt_and_before_encoding() {
    for in_queue in [false, true] {
        for replace_registration in [false, true] {
            let (k, mut u, mut rx) = setup(Node);
            let owner = selected(&k, &u);
            assert!(press(&k, &u, &owner));
            if in_queue {
                u.hear(rx.try_recv().unwrap()).await;
                assert!(u.wants_to_run());
            }
            let replacement = another(&u, Node, "1");
            if replace_registration {
                install(&u, replacement);
            } else {
                u.package = Some(replacement);
            }
            if !in_queue {
                u.hear(rx.try_recv().unwrap()).await;
                assert!(!u.wants_to_run());
            }
            let copy = running(&mut u);
            u.pump();
            assert!(u.calm() && u.user_at.is_none() && u.unopened && u.next == 0);
            assert!(lock(&copy.0).is_empty() && rx.is_empty());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_deferred_press_survives_sleep_or_a_failed_trial_but_not_an_accepted_rollback() {
    for runtime in [Rust, Node] {
        for trial in [None, Some(false), Some(true)] {
            let (k, mut u, mut rx) = setup(runtime);
            let owner = selected(&k, &u);
            let pressed = Instant::now();
            assert!(press(&k, &u, &owner));
            advance(Duration::from_secs(2)).await;
            u.hear(rx.try_recv().unwrap()).await;
            let old = running(&mut u);
            for id in 0..256 {
                u.say_first(&Inbound::Cancel { id });
            }
            u.pump();
            assert!(lock(&old.0).is_empty() && u.wants_to_run());
            u.end_run(false).await;
            if let Some(accepted) = trial {
                let previous = another(&u, runtime, "0");
                let original = u.package.replace(previous.clone());
                let candidate = running(&mut u);
                u.held = Some(Default::default());
                u.pump();
                assert!(lock(&candidate.0).is_empty());
                if accepted {
                    install(&u, previous);
                    u.accept();
                    assert!(!u.wants_to_run());
                    u.pump();
                    assert!(lock(&candidate.0).is_empty() && u.user_at.is_none() && rx.is_empty());
                    continue;
                }
                u.end_run(false).await;
                u.package = original;
            }
            advance(Duration::from_secs(10)).await;
            let awake = running(&mut u);
            u.pump();
            assert_eq!(*lock(&awake.0), [(surface(), Action::of(&false))]);
            let cause = u.causes.of(Some(u.next));
            assert_eq!((cause.by_user, u.user_at), (Some(pressed), Some(pressed)));
            assert!(!cause.is_by_user() && cause.click.is_none() && cause.window.is_none());
            u.end_run(false).await;
            u.package = Some(another(&u, runtime, "1"));
            install(&u, u.package.clone().unwrap());
            let next = running(&mut u);
            u.pump();
            assert!(lock(&next.0).is_empty() && rx.is_empty());
        }
    }
}

#[tokio::test]
async fn a_full_queue_or_turning_off_cannot_replay_a_press_on_restart() {
    for full in [false, true] {
        let (k, mut u, mut rx) = setup(Rust);
        let owner = selected(&k, &u);
        assert!(!k.press_trail(&u.id, &owner, surface(), Action::default()));
        assert!(!k.press_trail(&u.id, &owner, Surface::page("progress"), Action::of(&0)));
        if full {
            u.say(&Inbound::Cancel { id: 1 });
        }
        assert!(press(&k, &u, &owner));
        u.hear(rx.try_recv().unwrap()).await;
        assert_eq!(u.wants_to_run(), !full);
        assert!(u.user_at.is_none() && u.unopened);
        let (done, off) = oneshot::channel();
        u.hear(Msg::Off { why: Some(Why::User), done }).await;
        off.await.unwrap().unwrap();
        assert!(!press(&k, &u, &owner));
        u.turn_on(u.package.clone().unwrap(), false);
        let awake = running(&mut u);
        u.pump();
        assert!(lock(&awake.0).is_empty() && rx.is_empty() && u.calm());
    }
}
