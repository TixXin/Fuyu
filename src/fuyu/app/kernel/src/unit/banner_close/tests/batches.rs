use super::*;

#[tokio::test]
async fn deferring_by_count_or_bytes_preserves_each_origin_even_between_receipt_and_close() {
    for by_bytes in [false, true] {
        for replace in [false, true] {
            let id = if by_bytes { "x".repeat(fuyu_api::Parts::BODY_LIMIT) } else { CARD.into() };
            let mut rig = Rig::new(if by_bytes { Node } else { Rust });
            let rev = post(&mut rig.u, &id, &body());
            rig.k.finish_banner(&rig.u.id, &id, rev, Closed::Dismissed);
            rig.receive().await;
            assert_eq!(rig.u.queue.len(), 2);
            if by_bytes {
                rig.u.say_first(&Inbound::Drive { name: "y".repeat(8192), value: 0.0, final_value: true });
            } else {
                for id in 0..256 {
                    rig.u.say_first(&Inbound::Cancel { id });
                }
            }
            let full = rig.flush().await;
            assert_eq!(full.len(), if by_bytes { 1 } else { 256 });
            assert!(full.iter().all(|m| matches!(m, Inbound::Cancel { .. } | Inbound::Drive { .. })));
            assert_eq!(rig.u.queue.len(), 2);
            if replace {
                let old = rig.replace(Rust);
                assert!(rig.flush().await.is_empty() && old.take().is_empty());
            } else if by_bytes {
                assert!(matches!(&rig.flush().await[..], [
                    Inbound::Delivery { state: DeliveryState::Unavailable, revision, .. }
                ] if *revision == rev));
                assert_eq!(rig.u.queue.len(), 1);
                let old = rig.replace(Node);
                assert!(old.take().is_empty() && rig.flush().await.is_empty());
            } else {
                assert!(matches!(&rig.flush().await[..], [
                    Inbound::Delivery { state: DeliveryState::Unavailable, revision, .. },
                    Inbound::Closed { why: Closed::Dismissed, .. }
                ] if *revision == rev));
            }
            assert_eq!(rig.u.next, 0);
            assert!(rig.u.calm() && rig.u.user_at.is_none() && rig.u.unopened);
        }
    }
}

#[tokio::test]
async fn a_queued_answer_and_close_do_not_become_a_second_click_when_the_candidate_is_accepted() {
    for (from, to) in SWAPS {
        let mut rig = Rig::new(from);
        let revision = post(&mut rig.u, CARD, &request());
        let ticket = rig.k.answer_ticket(&rig.u.id, CARD, revision, 0);
        ticket.submit();
        rig.receive().await;
        assert_eq!(ticket.outcome(), AnswerOutcome::Queued);
        rig.finish(revision, Closed::Acted);
        rig.receive().await;
        assert_eq!(rig.u.queue.len(), 3);
        let old = rig.replace(to);
        rig.u.held = Some(Default::default());
        rig.u.show(Status::Updating);
        rig.u.phase = Phase::Starting { by: Instant::now() + rig.k.0.limits.start };
        rig.u.say_first(&Inbound::Start(Box::new(Start::new(1))));
        assert!(matches!(&rig.flush().await[..], [Inbound::Start(_)]));
        rig.u.phase = Phase::Running;
        rig.u.accept();
        ticket.submit();
        assert_eq!(ticket.outcome(), AnswerOutcome::Queued);
        assert!(rig.u.user_at.is_none() && rig.flush().await.is_empty() && old.take().is_empty());
        assert!(rig.mail.is_empty() && rig.u.calm());
        let fresh = post(&mut rig.u, CARD, &request());
        assert!(rig.k.take_banner_action(&rig.u.id, CARD, fresh));
    }
}

#[tokio::test]
async fn shutdown_and_accepting_a_package_without_code_leave_no_pending_notice() {
    for runtime in [Rust, Node] {
        for codeless in [false, true] {
            let mut rig = Rig::new(runtime);
            let rev = post(&mut rig.u, CARD, &request());
            rig.finish(rev, Closed::HandedBack);
            rig.receive().await;
            assert_eq!(rig.u.queue.len(), 2);
            if codeless {
                let mut package = rig.u.package.as_deref().unwrap().clone();
                package.code = None;
                let next = Arc::new(package);
                lock(&rig.k.0.book).packages.insert(rig.u.id.clone(), next.clone());
                rig.u.package = Some(next);
                rig.u.held = Some(Default::default());
                rig.u.phase = Phase::Resting;
                rig.u.copy = None;
                rig.u.accept();
                let rev = post(&mut rig.u, CARD, &body());
                rig.finish(rev, Closed::Dismissed);
                assert!(matches!(rig.u.phase, Phase::Idle) && !rig.u.wants_to_run());
            } else {
                let (done, stopped) = oneshot::channel();
                rig.u.hear(Msg::Close { done }).await;
                rig.u.tick().await;
                assert!(matches!(&rig.flush().await[..], [Inbound::Stop { .. }]));
                rig.u.stopped_with(raw(&())).await;
                assert!(stopped.await.unwrap().is_none());
                assert!(matches!(rig.u.phase, Phase::Resting));
            }
            assert!(rig.log.take().is_empty() && rig.u.queue.is_empty() && rig.mail.is_empty());
        }
    }
}

#[tokio::test]
async fn a_completed_handoff_cannot_be_taken_back_or_replayed_on_end_run() {
    let mut rig = Rig::new(Rust);
    let rev = post(&mut rig.u, CARD, &body());
    rig.finish(rev, Closed::Expired);
    rig.receive().await;
    rig.u.pump();
    let next = post(&mut rig.u, CARD, &body());
    rig.finish(next, Closed::Dismissed);
    rig.receive().await;
    rig.u.pump();
    assert_eq!(rig.u.queue.len(), 2);
    rig.u.end_run(false).await;
    let old = rig.replace(Node);
    assert!(matches!(&old.take()[..], [
        Inbound::Delivery { state: DeliveryState::Unavailable, revision, .. },
        Inbound::Closed { why: Closed::Expired, .. }
    ] if *revision == rev));
    assert!(rig.flush().await.is_empty() && rig.u.calm());
}
