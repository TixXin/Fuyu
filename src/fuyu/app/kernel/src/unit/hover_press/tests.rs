mod plain;

use std::sync::Mutex;

use fuyu_api::{Inbound, PluginRuntime::{Node, Rust}, raw, view::{Action, Hover, button}};
use tokio::time::{Duration, advance};

use super::*;
use crate::{PluginRecord, Running, unit::{Phase, pump::tests::setup}};

const SEAL: &str = "  记录\n7#\t";

fn card(kernel: &Kernel, unit: &Unit, reverse: bool) -> Placed {
    let surface = Surface::new(Point::Hover, "draft").with_instance(Some("one#two".into()));
    let mut buttons = vec![
        button("否").on(false).seals(SEAL).confirm("确认？"),
        button("是").on(true).seals("yes"),
        button("禁用").on(false).seals(SEAL).disabled(true),
        button("忙").on(false).seals(SEAL).busy(true),
        button("空").seals(SEAL),
        button("普通").on(false),
    ];
    if reverse {
        buttons.swap(0, 1);
    }
    let content = raw(&Hover::new().with_buttons(buttons)).unwrap();
    kernel.0.board.put(&unit.id, &surface, content.into(), unit.run, false).unwrap();
    kernel.placed(Point::Hover).remove(0)
}

fn owner(kernel: &Kernel, unit: &Unit) -> Weak<Package> {
    let Some(PluginRecord::Installed(state)) = kernel.plugin_states().remove(&*unit.id) else { panic!() };
    kernel.hover_owner(&unit.id, &state).unwrap()
}

#[derive(Default)]
struct Recorder(Mutex<Vec<(Surface, Action)>>);

impl Running for Recorder {
    fn stop(&self) {}

    fn turn(&self, count: u32, batch: Vec<u8>) {
        let messages: Vec<Inbound> = serde_json::from_slice(&batch).unwrap();
        assert_eq!(messages.len(), count as usize);
        for message in messages {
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

#[tokio::test(start_paused = true)]
async fn making_room_after_rejection_needs_another_confirmation() {
    for runtime in [Rust, Node] {
        let (kernel, mut unit, mut mail) = setup(runtime);
        let runner = running(&mut unit);
        let placed = card(&kernel, &unit, false);
        let package = owner(&kernel, &unit);
        unit.say(&Inbound::Cancel { id: 1 });
        let first = kernel.press_hover(&placed, &package, 0);
        assert_eq!(mail.len(), 1);
        unit.hear(mail.try_recv().unwrap()).await;
        assert_eq!(first.await, Ok(NotQueued));
        assert_eq!((unit.queue.len(), unit.user_at, unit.unopened), (1, None, true));
        unit.pump();
        unit.heard(b"[]", true).await;
        advance(Duration::from_secs(20)).await;
        unit.pump();
        assert!(unit.calm() && mail.is_empty() && lock(&runner.0).is_empty());
        let pressed = Instant::now();
        let second = kernel.press_hover(&placed, &package, 0);
        assert_eq!(mail.len(), 1);
        advance(Duration::from_millis(600)).await;
        unit.hear(mail.try_recv().unwrap()).await;
        assert_eq!(second.await, Ok(AnswerOutcome::Queued));
        assert_eq!((unit.queue.len(), unit.user_at, unit.unopened), (1, None, true));
        advance(Duration::from_millis(600)).await;
        unit.pump();
        unit.heard(b"[]", true).await;
        unit.pump();
        assert_eq!(*lock(&runner.0), [(placed.surface, Action::of(&false))]);
        let cause = unit.causes.of(Some(unit.next));
        assert_eq!((cause.by_user, unit.user_at, unit.unopened), (Some(pressed), Some(pressed), false));
        assert!(!super::super::is_fresh(pressed));
        let click = cause.by(&unit.id).caller().click.unwrap();
        assert!(click.take(SEAL) && !click.take(SEAL));
        assert!(mail.is_empty() && unit.calm());
    }
}

#[tokio::test(start_paused = true)]
async fn deferred_input_wakes_only_the_original_package_without_refreshing_user_time() {
    for runtime in [Rust, Node] {
        let (kernel, mut unit, mut mail) = setup(runtime);
        let placed = card(&kernel, &unit, false);
        let pressed = Instant::now();
        let receipt = kernel.press_hover(&placed, &owner(&kernel, &unit), 0);
        advance(Duration::from_secs(12)).await;
        assert_eq!(mail.len(), 1);
        unit.hear(mail.try_recv().unwrap()).await;
        assert_eq!(receipt.await, Ok(AnswerOutcome::Queued));
        assert!(unit.wants_to_run() && unit.user_at.is_none());
        let awake = running(&mut unit);
        unit.pump();
        let cause = unit.causes.of(Some(unit.next));
        assert_eq!((unit.user_at, cause.by_user), (Some(pressed), Some(pressed)));
        assert!(!cause.is_by_user() && cause.by(&unit.id).caller().click.is_none());
        assert_eq!(*lock(&awake.0), [(placed.surface, Action::of(&false))]);
        unit.end_run(true).await;
        let restarted = running(&mut unit);
        unit.pump();
        assert!(mail.is_empty() && unit.calm() && lock(&restarted.0).is_empty());
    }
}

#[tokio::test]
async fn replacing_registration_or_active_copy_before_admission_or_encoding_drops_the_press() {
    for runtime in [Rust, Node] {
        for queued in [false, true] {
            for replace_registration in [false, true] {
                let (kernel, mut unit, mut mail) = setup(runtime);
                let placed = card(&kernel, &unit, false);
                let package = owner(&kernel, &unit);
                let receipt = kernel.press_hover(&placed, &package, 0);
                assert_eq!(mail.len(), 1);
                if queued {
                    unit.hear(mail.try_recv().unwrap()).await;
                    assert_eq!(unit.queue.len(), 1);
                }
                let replacement = Arc::new(unit.package.as_deref().unwrap().clone());
                if replace_registration {
                    lock(&kernel.0.book).packages.insert(unit.id.clone(), replacement);
                    assert_eq!(kernel.press_hover(&placed, &package, 0).await, Ok(Stale));
                } else {
                    unit.package = Some(replacement);
                }
                if !queued {
                    unit.hear(mail.try_recv().unwrap()).await;
                    assert!(unit.queue.is_empty());
                }
                assert_eq!(receipt.await, Ok(if queued { AnswerOutcome::Queued } else { Stale }));
                let runner = running(&mut unit);
                unit.pump();
                assert!(unit.calm() && mail.is_empty() && lock(&runner.0).is_empty());
                assert_eq!((unit.user_at, unit.unopened, unit.next), (None, true, 0));
            }
        }
    }
}

#[tokio::test]
async fn withdrawn_reposted_and_reordered_cards_do_not_inherit_old_input() {
    for reverse in [false, true] {
        let (kernel, mut unit, mut mail) = setup(Node);
        let runner = running(&mut unit);
        let old = card(&kernel, &unit, false);
        let package = owner(&kernel, &unit);
        let receipt = kernel.press_hover(&old, &package, 0);
        kernel.0.board.remove(&unit.id, &old.surface).unwrap();
        let next = card(&kernel, &unit, reverse);
        assert_ne!(old.revision, next.revision);
        assert_eq!(kernel.press_hover(&old, &package, 0).await, Ok(Stale));
        assert_eq!(mail.len(), 1);
        unit.hear(mail.try_recv().unwrap()).await;
        assert_eq!(receipt.await, Ok(Stale));
        assert!(unit.queue.is_empty() && unit.user_at.is_none());
        let confirmed = kernel.press_hover(&next, &package, usize::from(reverse));
        unit.hear(mail.try_recv().unwrap()).await;
        assert_eq!(confirmed.await, Ok(AnswerOutcome::Queued));
        unit.pump();
        assert_eq!(*lock(&runner.0), [(next.surface, Action::of(&false))]);
    }
}

#[tokio::test]
async fn only_a_live_sealed_button_can_use_the_mailbox_and_admission() {
    let (kernel, mut unit, mut mail) = setup(Rust);
    let placed = card(&kernel, &unit, false);
    let package = owner(&kernel, &unit);
    let mut different = placed.clone();
    different.surface.instance = None;
    assert_eq!(kernel.press_hover(&different, &package, 0).await, Ok(Stale));
    different = placed.clone();
    different.content = placed.content.as_ref().to_owned().into();
    assert_eq!(kernel.press_hover(&different, &package, 0).await, Ok(Stale));
    different = placed.clone();
    different.revision += 1;
    assert_eq!(kernel.press_hover(&different, &package, 0).await, Ok(Stale));
    assert!(mail.is_empty());
    for index in [2, 3, 4, 5, usize::MAX] {
        let receipt = kernel.press_hover(&placed, &package, index);
        unit.hear(mail.try_recv().unwrap()).await;
        assert_eq!(receipt.await, Ok(Stale));
        assert!(unit.queue.is_empty() && unit.user_at.is_none() && unit.unopened);
    }
    let busy = {
        let _book = lock(&kernel.0.book);
        kernel.press_hover(&placed, &package, 0)
    };
    assert_eq!(busy.await, Ok(NotQueued));
    assert!(mail.is_empty());
    drop(mail);
    assert_eq!(kernel.press_hover(&placed, &package, 0).await, Ok(NotQueued));
}

#[tokio::test]
async fn a_lost_receipt_does_not_prove_the_action_was_refused() {
    let (kernel, mut unit, mut mail) = setup(Node);
    let runner = running(&mut unit);
    let placed = card(&kernel, &unit, false);
    let receipt = kernel.press_hover(&placed, &owner(&kernel, &unit), 0);
    let Msg::HoverPress(press, reply) = mail.try_recv().unwrap() else { panic!() };
    drop(reply);
    assert!(receipt.await.is_err());
    assert_eq!(unit.enqueue_hover(press), AnswerOutcome::Queued);
    unit.pump();
    assert_eq!(*lock(&runner.0), [(placed.surface, Action::of(&false))]);
    assert!(mail.is_empty());
}
