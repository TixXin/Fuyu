use super::*;
use crate::unit::{After, is_fresh};

#[tokio::test(start_paused = true)]
async fn full_queue_then_a_new_press_preserves_the_new_time_and_single_use_seal() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let author = Author::running(&mut rig.unit);
        let owner = rig.owner();
        rig.unit.say(&Inbound::Cancel { id: 42 });
        assert!(rig.post(&owner, None, SEAL));
        rig.unit.hear(rig.mail.try_recv().unwrap()).await;
        assert_eq!(rig.unit.queue.len(), 1);
        rig.unit.pump();
        rig.unit.heard(b"[]", true).await;
        rig.unit.pump();
        assert!(author.empty() && rig.unit.calm() && rig.mail.is_empty());
        assert_eq!((rig.unit.user_at, rig.unit.unopened, rig.unit.next), (None, true, 0));

        advance(Duration::from_secs(12)).await;
        let pressed = Instant::now();
        assert!(rig.post(&owner, None, SEAL));
        advance(Duration::from_millis(600)).await;
        rig.receive(true).await;
        advance(Duration::from_millis(600)).await;
        rig.unit.pump();
        rig.unit.heard(b"[]", true).await;
        rig.unit.pump();
        author.one(&rig.unit, pressed, None, SEAL);
        assert!(!is_fresh(pressed) && rig.unit.calm());
    }
}

#[tokio::test(start_paused = true)]
async fn two_inputs_keep_their_values_and_each_has_its_own_time_without_a_seal() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let author = Author::running(&mut rig.unit);
        let owner = rig.owner();
        let mut last = None;
        for (index, value) in [json!(""), json!(false)].into_iter().enumerate() {
            let pressed = Instant::now();
            assert!(rig.post(&owner, Some(value.clone()), ""));
            advance(Duration::from_millis(120)).await;
            rig.unit.hear(rig.mail.try_recv().unwrap()).await;
            assert_eq!((rig.unit.queue.len(), rig.unit.user_at), (1, last));
            rig.unit.pump();
            rig.unit.heard(b"[]", true).await;
            let received = lock(&author.0);
            assert_eq!(received.len(), index + 1);
            let (seq, act) = &received[index];
            assert_eq!(act.value, Some(value));
            let cause = rig.unit.causes.of(Some(*seq));
            last = Some(pressed);
            assert_eq!((cause.by_user, rig.unit.user_at), (last, last));
            assert!(cause.is_by_user() && cause.click.is_none() && !rig.unit.unopened);
        }
        assert!(rig.mail.is_empty() && rig.unit.calm());
    }
}

#[tokio::test(start_paused = true)]
async fn identical_presses_each_deliver_once_and_an_unsealed_button_has_no_click() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let author = Author::running(&mut rig.unit);
        let owner = rig.owner();
        for (index, seal) in [SEAL, SEAL, ""].into_iter().enumerate() {
            let pressed = Instant::now();
            assert!(rig.post(&owner, None, seal));
            rig.unit.hear(rig.mail.try_recv().unwrap()).await;
            assert_eq!(rig.unit.queue.len(), 1);
            rig.unit.pump();
            rig.unit.heard(b"[]", true).await;
            let seq = lock(&author.0)[index].0;
            let cause = rig.unit.causes.of(Some(seq));
            assert_eq!((cause.by_user, rig.unit.user_at), (Some(pressed), Some(pressed)));
            let caller = cause.by(&rig.unit.id).caller();
            assert!(caller.by_user);
            if seal.is_empty() {
                assert!(caller.click.is_none());
            } else {
                let click = caller.click.unwrap();
                assert!(click.take(SEAL) && !click.take(SEAL));
            }
            advance(Duration::from_millis(100)).await;
        }
        assert_eq!(lock(&author.0).len(), 3);
        assert!(rig.mail.is_empty() && rig.unit.calm());
    }
}

#[tokio::test(start_paused = true)]
async fn delayed_input_wakes_the_same_install_without_extending_user_privileges() {
    for runtime in [Rust, Node] {
        let by = Instant::now() + Duration::from_secs(90);
        for phase in [
            Phase::Idle, Phase::Launching, Phase::Starting { by },
            Phase::Stopping { by, then: After::Idle }, Phase::Stopping { by, then: After::Afresh },
        ] {
            let mut rig = Rig::new(runtime);
            let pressed = Instant::now();
            assert!(rig.post(&rig.owner(), Some(json!("保留原文")), SEAL));
            advance(Duration::from_secs(6)).await;
            if matches!(phase, Phase::Starting { .. }) {
                rig.unit.show(Status::Starting);
                rig.unit.held = Some(Default::default());
            }
            rig.unit.phase = phase;
            rig.receive(true).await;
            assert!(rig.unit.wants_to_run());
            advance(Duration::from_secs(6)).await;
            rig.unit.held = None;
            let awake = Author::running(&mut rig.unit);
            rig.unit.pump();
            awake.one(&rig.unit, pressed, Some(json!("保留原文")), SEAL);
            assert!(!is_fresh(pressed));
            rig.unit.end_run(false).await;
            let again = Author::running(&mut rig.unit);
            rig.unit.pump();
            assert!(again.empty() && rig.unit.calm());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_byte_limit_deferral_keeps_the_owner_seal_and_timestamp_until_the_next_batch() {
    for replaced in [false, true] {
        let mut rig = Rig::new(Node);
        let author = Author::running(&mut rig.unit);
        let value = json!("x".repeat(fuyu_api::Parts::BODY_LIMIT));
        let pressed = Instant::now();
        assert!(rig.post(&rig.owner(), Some(value.clone()), SEAL));
        rig.receive(true).await;
        rig.unit.say_first(&Inbound::Drive { name: "y".repeat(8192), value: 0.0, final_value: true });
        rig.unit.pump();
        assert!(author.empty() && rig.unit.turn.is_some());
        assert_eq!((rig.unit.queue.len(), rig.unit.user_at, rig.unit.unopened), (1, None, true));
        assert!(rig.unit.causes.of(Some(rig.unit.next)).by_user.is_none());
        rig.unit.heard(b"[]", true).await;
        advance(Duration::from_secs(2)).await;
        if replaced {
            register(&rig.unit, package(&rig.unit, Node));
        }
        rig.unit.pump();
        assert!(rig.unit.queue.is_empty() && rig.mail.is_empty());
        if replaced {
            assert!(author.empty() && rig.unit.calm() && rig.unit.user_at.is_none() && rig.unit.unopened);
        } else {
            author.one(&rig.unit, pressed, Some(value), SEAL);
        }
    }
}

#[tokio::test]
async fn an_oversized_act_cannot_grant_a_click() {
    let mut rig = Rig::new(Rust);
    let author = Author::running(&mut rig.unit);
    assert!(rig.post(&rig.owner(), Some(json!("x".repeat(fuyu_api::MESSAGE_LIMIT))), SEAL));
    rig.receive(true).await;
    rig.unit.pump();
    assert!(author.empty() && rig.unit.calm() && rig.unit.unopened && rig.unit.user_at.is_none());
    let cause = rig.unit.causes.of(Some(rig.unit.next));
    assert!(cause.by_user.is_none() && cause.click.is_none());
}

#[tokio::test]
async fn receiving_during_stop_or_trial_cannot_enqueue_or_mark_a_user() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let author = Author::running(&mut rig.unit);
        let owner = rig.owner();
        let (done, _rested) = oneshot::channel();
        assert!(rig.kernel.0.send(&rig.unit.id, Msg::Rest { patience: None, done }));
        assert!(rig.post(&owner, None, SEAL));
        rig.unit.hear(rig.mail.try_recv().unwrap()).await;
        rig.unit.tick().await;
        rig.unit.pump();
        assert!(matches!(rig.unit.phase, Phase::Stopping { then: After::Rest { .. }, .. }));
        rig.receive(false).await;
        assert!(author.empty() && !rig.post(&owner, None, SEAL));

        let mut rig = Rig::new(runtime);
        let trial = Author::running(&mut rig.unit);
        for pending in [true, false] {
            assert!(rig.post(&rig.owner(), None, SEAL));
            rig.unit.trial = pending.then(|| oneshot::channel().0);
            rig.unit.held = Some(Default::default());
            rig.receive(false).await;
            rig.unit.pump();
            assert!(trial.empty() && rig.unit.calm());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn only_returning_to_the_original_install_preserves_a_queued_action() {
    enum Outcome { Failed, Accepted, NoCode }
    for (before, after) in UPDATES {
        for outcome in [Outcome::Failed, Outcome::Accepted, Outcome::NoCode] {
            let mut rig = Rig::new(before);
            let first = Author::running(&mut rig.unit);
            let owner = rig.owner();
            let pressed = Instant::now();
            assert!(rig.post(&owner, Some(json!("原文")), SEAL));
            rig.receive(true).await;
            for id in 0..256 {
                rig.unit.say_first(&Inbound::Cancel { id });
            }
            rig.unit.pump();
            assert!(first.empty() && rig.unit.wants_to_run() && rig.unit.user_at.is_none());
            rig.unit.end_run(false).await;
            let mut next = package(&rig.unit, after);
            if matches!(outcome, Outcome::NoCode) {
                Arc::make_mut(&mut next).code = None;
            }
            let original = rig.unit.package.replace(next.clone());
            rig.unit.phase = Phase::Resting;
            rig.unit.held = Some(Default::default());
            let candidate = next.code.as_ref().map(|_| Author::running(&mut rig.unit));
            rig.unit.pump();
            assert!(candidate.as_ref().is_none_or(|author| author.empty()));
            assert_eq!((rig.unit.queue.len(), rig.unit.user_at, rig.unit.unopened), (1, None, true));
            advance(Duration::from_secs(3)).await;
            if matches!(outcome, Outcome::Failed) {
                rig.unit.end_run(false).await;
                rig.unit.package = original;
                let restored = Author::running(&mut rig.unit);
                rig.unit.pump();
                restored.one(&rig.unit, pressed, Some(json!("原文")), SEAL);
            } else {
                register(&rig.unit, next);
                rig.unit.accept();
                assert!(!rig.unit.wants_to_run());
                rig.unit.pump();
                assert!(rig.unit.user_at.is_none() && rig.unit.unopened);
                assert!(!rig.post(&owner, None, SEAL));
                if matches!(outcome, Outcome::NoCode) {
                    assert!(!rig.post(&rig.owner(), None, SEAL));
                }
            }
            assert!(first.empty() && candidate.as_ref().is_none_or(|author| author.empty()));
            assert!(rig.unit.queue.is_empty() && rig.mail.is_empty());
        }
    }
}
