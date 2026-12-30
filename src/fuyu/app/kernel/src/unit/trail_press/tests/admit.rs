use std::task::{Context, Poll, Waker};

use tokio::sync::mpsc;

use super::*;
use crate::AnswerOutcome::{self, NotQueued, Queued, Stale, Unknown};

mod delivery;

fn submit(kernel: &Kernel, unit: &Unit) -> impl Future<Output = AnswerOutcome> + use<> {
    kernel.submit_trail(&unit.id, &selected(kernel, unit), surface(), Action::of(&false)).unwrap()
}

fn untouched(unit: &Unit) {
    assert!(unit.user_at.is_none() && unit.unopened);
    let cause = unit.causes.of(Some(unit.next));
    assert!(cause.by_user.is_none() && cause.click.is_none() && cause.window.is_none());
}

#[tokio::test]
async fn an_invalid_target_busy_registration_and_closed_mailbox_do_not_post() {
    for runtime in [Rust, Node] {
        let (k, u, mut mail) = setup(runtime);
        let owner = selected(&k, &u);
        for (at, action) in [
            (Surface::page("progress"), Action::of(&false)),
            (Surface::new(Point::Settings, "progress"), Action::of(&false)),
            (surface(), Action::default()),
            (surface(), Action::new("false true".into())),
        ] {
            assert!(matches!(k.submit_trail(&u.id, &owner, at, action), Err(Stale)));
        }
        let send = || k.submit_trail(&u.id, &owner, surface(), Action::of(&false));
        {
            let _busy = lock(&k.0.book);
            assert!(matches!(send(), Err(NotQueued)));
        }
        {
            let _busy = lock(&u.status);
            assert!(matches!(send(), Err(NotQueued)));
        }
        u.show(Status::Updating);
        assert!(matches!(send(), Err(Stale)));
        u.show(Status::Idle);
        mail.close();
        assert!(matches!(send(), Err(NotQueued)));
        assert!(!press(&k, &u, &owner));
        assert!(mail.is_empty() && u.calm());
        untouched(&u);
    }
}

#[tokio::test(start_paused = true)]
async fn admission_precedes_delivery_and_preserves_the_original_click_time() {
    for runtime in [Rust, Node] {
        let (k, mut u, mut mail) = setup(runtime);
        let pressed = Instant::now();
        let mut receipt = std::pin::pin!(submit(&k, &u));
        let mut cx = Context::from_waker(Waker::noop());
        assert_eq!(mail.len(), 1);
        assert!(u.calm() && !u.wants_to_run());
        assert!(receipt.as_mut().poll(&mut cx).is_pending());
        advance(Duration::from_secs(6)).await;
        u.hear(mail.try_recv().unwrap()).await;
        assert_eq!(receipt.as_mut().poll(&mut cx), Poll::Ready(Queued));
        assert!(mail.is_empty() && u.wants_to_run() && u.queue.len() == 1);
        untouched(&u);
        let author = running(&mut u);
        assert!(lock(&author.0).is_empty());
        advance(Duration::from_secs(6)).await;
        u.pump();
        assert_eq!(*lock(&author.0), [(surface(), Action::of(&false))]);
        let cause = u.causes.of(Some(u.next));
        assert_eq!((cause.by_user, u.user_at, u.unopened), (Some(pressed), Some(pressed), false));
        assert!(!cause.is_by_user() && cause.click.is_none() && cause.window.is_none());
        u.heard(b"[]", true).await;
        u.pump();
        assert!(u.calm() && mail.is_empty());
        assert_eq!(lock(&author.0).len(), 1);
    }
}

#[tokio::test(start_paused = true)]
async fn a_full_queue_never_replays_and_only_a_new_click_can_retry() {
    for runtime in [Rust, Node] {
        let (k, mut u, mut mail) = setup(runtime);
        let refused = submit(&k, &u);
        u.say(&Inbound::Cancel { id: 1 });
        u.hear(mail.try_recv().unwrap()).await;
        assert_eq!(refused.await, NotQueued);
        assert!(mail.is_empty() && u.queue.len() == 1 && !u.wants_to_run());
        let author = running(&mut u);
        u.pump();
        u.heard(b"[]", true).await;
        u.pump();
        assert!(u.calm() && lock(&author.0).is_empty());
        untouched(&u);

        advance(Duration::from_secs(12)).await;
        let retry = Instant::now();
        let first = submit(&k, &u);
        advance(Duration::from_millis(200)).await;
        let second = submit(&k, &u);
        assert_eq!(mail.len(), 2);
        u.hear(mail.try_recv().unwrap()).await;
        u.hear(mail.try_recv().unwrap()).await;
        assert_eq!((second.await, first.await), (NotQueued, Queued));
        untouched(&u);
        u.pump();
        assert_eq!(*lock(&author.0), [(surface(), Action::of(&false))]);
        assert_eq!(u.causes.of(Some(u.next)).by_user, Some(retry));
        assert_eq!(u.user_at, Some(retry));
        u.heard(b"[]", true).await;
        u.pump();
        assert!(mail.is_empty() && u.calm() && lock(&author.0).len() == 1);
    }
}

#[tokio::test]
async fn disabling_a_unit_ahead_of_its_mail_prevents_admission_and_replay_on_restart() {
    for runtime in [Rust, Node] {
        let (k, mut u, mut mail) = setup(runtime);
        let (done, off) = oneshot::channel();
        assert!(k.0.send(&u.id, Msg::Off { why: Some(Why::User), done }));
        let receipt = submit(&k, &u);
        assert_eq!(mail.len(), 2);
        u.hear(mail.try_recv().unwrap()).await;
        off.await.unwrap().unwrap();
        u.hear(mail.try_recv().unwrap()).await;
        assert_eq!(receipt.await, Stale);
        assert!(!u.wants_to_run());
        u.turn_on(u.package.clone().unwrap(), false);
        let author = running(&mut u);
        u.pump();
        assert!(u.calm() && mail.is_empty() && lock(&author.0).is_empty());
        untouched(&u);
    }
}

#[tokio::test]
async fn changing_the_install_or_unit_invalidates_mail_and_queued_input_at_separate_boundaries() {
    enum Change { Registered, Active, Reinstalled, Channel, Status, Disabled, Updating }
    for runtime in [Rust, Node] {
        for queued in [false, true] {
            for change in [Change::Registered, Change::Active, Change::Reinstalled, Change::Channel,
                Change::Status, Change::Disabled, Change::Updating] {
                let (k, mut u, mut mail) = setup(runtime);
                let owner = selected(&k, &u);
                let receipt = submit(&k, &u);
                if queued {
                    u.hear(mail.try_recv().unwrap()).await;
                    assert!(u.wants_to_run());
                }
                let (tx, other) = mpsc::unbounded_channel();
                let replacement = Arc::new(u.package.as_deref().unwrap().clone());
                {
                    let mut book = lock(&k.0.book);
                    match change {
                        Change::Registered => { book.packages.insert(u.id.clone(), replacement); }
                        Change::Active => u.package = Some(replacement),
                        Change::Reinstalled => {
                            let replacement = another(&u, runtime, "1");
                            book.packages.insert(u.id.clone(), replacement.clone());
                            u.package = Some(replacement);
                        }
                        Change::Channel => book.units.get_mut(&u.id).unwrap().tx = tx,
                        Change::Status => book.units.get_mut(&u.id).unwrap().status = Arc::new(Mutex::new(Status::Idle)),
                        Change::Disabled => assert!(book.roster.turn_off(&u.id, Why::User)),
                        Change::Updating => book.roster.plugins.get_mut(&*u.id).unwrap().updating = Some("trial".into()),
                    }
                }
                if !queued {
                    u.hear(mail.try_recv().unwrap()).await;
                    assert!(!u.wants_to_run());
                }
                assert_eq!(receipt.await, if queued { Queued } else { Stale });
                let author = running(&mut u);
                u.pump();
                assert!(u.calm() && mail.is_empty() && other.is_empty() && lock(&author.0).is_empty());
                untouched(&u);
                if matches!(change, Change::Reinstalled) {
                    assert!(matches!(k.submit_trail(&u.id, &owner, surface(), Action::of(&false)), Err(Stale)));
                    let fresh = submit(&k, &u);
                    u.hear(mail.try_recv().unwrap()).await;
                    assert_eq!(fresh.await, Queued);
                    u.pump();
                    assert_eq!(*lock(&author.0), [(surface(), Action::of(&false))]);
                }
            }
        }
    }
}

#[tokio::test]
async fn a_lost_reply_is_unknown_and_dropping_the_waiter_does_not_cancel_a_press() {
    for runtime in [Rust, Node] {
        let (k, mut u, mut mail) = setup(runtime);
        let author = running(&mut u);
        let lost = submit(&k, &u);
        let Msg::TrailPress(press, reply) = mail.try_recv().unwrap() else { panic!() };
        drop(reply);
        assert_eq!(lost.await, Unknown);
        assert_eq!(u.enqueue_trail(press), Queued);
        u.pump();
        u.heard(b"[]", true).await;
        assert_eq!(*lock(&author.0), [(surface(), Action::of(&false))]);
        assert!(mail.is_empty() && u.calm());

        drop(submit(&k, &u));
        u.hear(mail.try_recv().unwrap()).await;
        assert_eq!(u.queue.len(), 1);
        u.pump();
        u.heard(b"[]", true).await;
        assert_eq!(*lock(&author.0), vec![(surface(), Action::of(&false)); 2]);
        assert!(mail.is_empty() && u.calm());
        let lost_mail = submit(&k, &u);
        drop(mail);
        assert_eq!(lost_mail.await, Unknown);
        assert!(u.calm());
    }
}
