mod lifecycle;

use std::sync::Mutex;

use fuyu_api::{Inbound, Manifest, PluginRuntime::{self, Node, Rust}, PointEntry};

use super::*;
use crate::{PluginRecord, Running, Why, unit::pump::tests::setup};

const SWAPS: [(PluginRuntime, PluginRuntime); 4] = [
    (Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust),
];

fn widget(instance: &str) -> Surface {
    Surface::new(Point::Widget, "clock").with_instance(Some(instance.into()))
}

fn owner(kernel: &Kernel, id: &str) -> PluginState {
    let Some(PluginRecord::Installed(state)) = kernel.plugin_states().remove(id) else { panic!() };
    state
}

fn replace(unit: &mut Unit, runtime: PluginRuntime) {
    let mut package = unit.package.as_deref().unwrap().clone();
    let manifest = Manifest::new(unit.id.to_string(), "1".into(), "MIT".into(),
        Default::default(), Default::default(), "i".into());
    package.manifest = Arc::new(manifest.with_runtime(runtime).with_points(vec![
        PointEntry::new(Point::Widget, "clock".into(), Default::default()),
        PointEntry::new(Point::IslandPage, "main".into(), Default::default()),
    ]));
    let package = Arc::new(package);
    let mut book = lock(&unit.shared.book);
    book.roster.plugins.get_mut(&*unit.id).unwrap().runtime = runtime;
    book.packages.insert(unit.id.clone(), package.clone());
    unit.package = Some(package);
}

fn idle(runtime: PluginRuntime) -> (Kernel, Unit, mpsc::UnboundedReceiver<Msg>) {
    let (kernel, mut unit, mail) = setup(runtime);
    replace(&mut unit, runtime);
    (kernel, unit, mail)
}

fn untouched(unit: &Unit) {
    assert!(unit.unopened && unit.visible.is_empty() && unit.user_at.is_none());
    assert!(unit.queue.is_empty() && unit.waiting.is_empty() && !unit.wants_to_run());
    assert!(unit.beginning.is_none() && unit.copy.is_none());
    assert_eq!(unit.run, 0);
    assert!(lock(&unit.shared.launched).is_empty());
}

#[derive(Default)]
struct Recorder(Mutex<Vec<(Surface, bool)>>);

impl Running for Recorder {
    fn stop(&self) {}

    fn turn(&self, count: u32, batch: Vec<u8>) {
        let messages: Vec<Inbound> = serde_json::from_slice(&batch).unwrap();
        assert_eq!(messages.len(), count as usize);
        for message in messages {
            let Inbound::Visible { surface, visible } = message else { panic!() };
            lock(&self.0).push((surface, visible));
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
async fn only_a_declared_full_target_with_live_installation_proof_can_be_posted() {
    for runtime in [Rust, Node] {
        let (kernel, unit, mail) = idle(runtime);
        let state = owner(&kernel, &unit.id);
        for bad in [
            Surface::new(Point::Widget, "clock"), widget(""), widget("1"), widget("desktop/"),
            Surface::new(Point::Widget, "other").with_instance(Some("desktop/1".into())),
            Surface::page("main").with_instance(Some("desktop/1".into())),
            Surface::page("clock"), Surface::new(Point::Window, "main"),
        ] {
            for visible in [true, false] {
                assert!(kernel.visible_for(&unit.id, &state, bad.clone(), visible).is_none());
            }
        }
        let package = lock(&kernel.0.book).packages.remove(&unit.id).unwrap();
        let unknown = owner(&kernel, &unit.id);
        lock(&kernel.0.book).packages.insert(unit.id.clone(), package);
        assert!(kernel.visible_for(&unit.id, &unknown, widget("desktop/1"), true).is_none());
        for case in 0..8 {
            let mut stale = state.clone();
            match case {
                0 => stale.off = Some(Why::User),
                1 => stale.paused = true,
                2 => stale.update_pending = true,
                3 => stale.runtime_blocked = true,
                4 => stale.status = None,
                5 => stale.since += 1,
                6 => stale.version = Some("2".into()),
                _ => stale.runtime = if runtime == Rust { Node } else { Rust },
            }
            assert!(kernel.visible_for(&unit.id, &stale, Surface::page("main"), true).is_none());
        }
        assert!(mail.is_empty());
        untouched(&unit);
    }
}

#[tokio::test]
async fn same_version_swaps_and_a_return_to_the_same_runtime_invalidate_both_boundaries() {
    for (from, to) in SWAPS {
        for back in [false, true] {
            let (kernel, mut unit, mut mail) = idle(from);
            let old = owner(&kernel, &unit.id);
            let original = Arc::downgrade(unit.package.as_ref().unwrap());
            let card = widget("desktop/b/1");
            let mut receipt = kernel.visible_for(&unit.id, &old, card.clone(), true).unwrap();
            assert_eq!(mail.len(), 1);
            assert_eq!(receipt.try_recv(), Err(oneshot::error::TryRecvError::Empty));
            untouched(&unit);
            replace(&mut unit, to);
            if back { replace(&mut unit, from); }
            assert!(original.upgrade().is_none());
            assert!(kernel.visible_for(&unit.id, &old, card.clone(), true).is_none());
            unit.hear(mail.try_recv().unwrap()).await;
            assert!(receipt.await.is_err() && mail.is_empty());
            untouched(&unit);
            let copy = running(&mut unit);
            let fresh = owner(&kernel, &unit.id);
            let accepted = kernel.visible_for(&unit.id, &fresh, card.clone(), true).unwrap();
            unit.hear(mail.try_recv().unwrap()).await;
            assert_eq!(accepted.await.unwrap(), Status::Running);
            unit.pump();
            assert_eq!(unit.visible, [card.clone()].into());
            assert_eq!(*lock(&copy.0), [(card, true)]);
        }
    }
}

#[tokio::test]
async fn a_stale_hide_cannot_erase_a_new_recovery_or_affect_a_sibling_or_home_card() {
    for (from, to) in SWAPS {
        let (kernel, mut unit, mut mail) = idle(from);
        let first = widget("desktop/1");
        let second = widget("desktop/2");
        let home = widget("1");
        let old = owner(&kernel, &unit.id);
        let hide = kernel.visible_for(&unit.id, &old, first.clone(), false).unwrap();
        let late = mail.try_recv().unwrap();
        replace(&mut unit, to);
        let copy = running(&mut unit);
        let current = owner(&kernel, &unit.id);
        kernel.visible(&unit.id, home.clone(), true);
        unit.hear(mail.try_recv().unwrap()).await;
        for (card, visible) in [(&first, true), (&first, true), (&second, false)] {
            let ack = kernel.visible_for(&unit.id, &current, card.clone(), visible).unwrap();
            unit.hear(mail.try_recv().unwrap()).await;
            assert_eq!(ack.await.unwrap(), Status::Running);
        }
        unit.hear(late).await;
        assert!(hide.await.is_err());
        assert!(kernel.visible_for(&unit.id, &old, first.clone(), false).is_none());
        assert_eq!(unit.visible, [first.clone(), home.clone()].into());
        assert!(!unit.unopened && unit.user_at.is_none());
        for _ in 0..2 {
            let ack = kernel.visible_for(&unit.id, &current, first.clone(), false).unwrap();
            unit.hear(mail.try_recv().unwrap()).await;
            assert_eq!(ack.await.unwrap(), Status::Running);
        }
        assert_eq!(unit.visible, [home.clone()].into());
        unit.pump();
        assert_eq!(*lock(&copy.0), [(home, true), (first.clone(), true), (first, false)]);
        assert!(mail.is_empty());
    }
}

#[tokio::test]
async fn unavailable_or_detached_targets_do_not_open_or_wake_at_either_boundary() {
    for runtime in [Rust, Node] {
        for case in 0..12 {
            let (kernel, mut unit, mut mail) = idle(runtime);
            let state = owner(&kernel, &unit.id);
            let post = || kernel.visible_for(&unit.id, &state, widget("desktop/1"), true);
            let pending = post().unwrap();
            {
                let mut book = lock(&kernel.0.book);
                let entry = book.roster.plugins.get_mut(&*unit.id).unwrap();
                match case {
                    0 => entry.off = Some(Why::User),
                    1 => entry.updating = Some("next".into()),
                    2 => entry.folder = "elsewhere".into(),
                    3 => entry.since += 1,
                    4 => entry.runtime = if runtime == Rust { Node } else { Rust },
                    5 => { book.roster.paused.insert(unit.id.to_string()); }
                    6 => { book.roster.missing_runtime.insert(unit.id.to_string()); }
                    7 => *lock(&unit.status) = Status::Updating,
                    8 => *lock(&unit.status) = Status::Off { why: Some(Why::User) },
                    9 => kernel.0.closing.store(true, Ordering::SeqCst),
                    10 => mail.close(),
                    _ => { book.units.remove(&unit.id); }
                }
            }
            assert!(post().is_none());
            assert_eq!(mail.len(), 1);
            unit.hear(mail.try_recv().unwrap()).await;
            assert!(pending.await.is_err() && mail.is_empty());
            untouched(&unit);
        }
    }
}

#[tokio::test]
async fn even_with_the_same_manifest_both_the_channel_and_the_active_package_must_match() {
    for case in 0..8 {
        let (kernel, mut unit, mut mail) = idle(Node);
        let state = owner(&kernel, &unit.id);
        let receipt = kernel.visible_for(&unit.id, &state, Surface::page("main"), true).unwrap();
        let (other, _keep_open) = mpsc::unbounded_channel();
        let clone = Arc::new(unit.package.as_deref().unwrap().clone());
        match case {
            0 => unit.package = Some(clone),
            1 => {
                lock(&kernel.0.book).packages.insert(unit.id.clone(), clone.clone());
                unit.package = Some(clone);
            }
            2 => lock(&kernel.0.book).units.get_mut(&unit.id).unwrap().tx = other,
            3 => {
                lock(&kernel.0.book).units.get_mut(&unit.id).unwrap().tx = other.clone();
                unit.tx = other;
            }
            4 => unit.status = Arc::new(Mutex::new(Status::Idle)),
            5 => unit.closing = true,
            6 => unit.rest(None, oneshot::channel().0),
            _ => unit.phase = Phase::Resting,
        }
        unit.hear(mail.try_recv().unwrap()).await;
        assert!(receipt.await.is_err() && mail.is_empty());
        untouched(&unit);
    }
}

#[tokio::test]
async fn neither_a_trial_nor_a_runner_awaiting_acceptance_takes_visibility() {
    for runtime in [Rust, Node] {
        for trial in [true, false] {
            let (kernel, mut unit, mut mail) = idle(runtime);
            let copy = running(&mut unit);
            let state = owner(&kernel, &unit.id);
            let ack = kernel.visible_for(&unit.id, &state, widget("desktop/2"), true).unwrap();
            unit.held = Some(Default::default());
            unit.trial = trial.then(|| oneshot::channel().0);
            unit.hear(mail.try_recv().unwrap()).await;
            assert!(ack.await.is_err());
            unit.pump();
            assert!(unit.visible.is_empty() && unit.unopened && !unit.wants_to_run());
            assert!(unit.queue.is_empty() && lock(&copy.0).is_empty());
        }
    }
}

#[tokio::test]
async fn dropping_the_receipt_before_admission_cancels_only_that_change() {
    let (kernel, mut unit, mut mail) = idle(Rust);
    let state = owner(&kernel, &unit.id);
    drop(kernel.visible_for(&unit.id, &state, widget("desktop/1"), true).unwrap());
    unit.hear(mail.try_recv().unwrap()).await;
    untouched(&unit);
    let copy = running(&mut unit);
    let page = Surface::page("main");
    let accepted = kernel.visible_for(&unit.id, &state, page.clone(), true).unwrap();
    unit.hear(mail.try_recv().unwrap()).await;
    assert_eq!(accepted.await.unwrap(), Status::Running);
    unit.pump();
    assert_eq!(*lock(&copy.0), [(page, true)]);
}
