use super::*;

#[tokio::test(start_paused = true)]
async fn two_submissions_have_separate_replies_and_open_only_the_bound_view_at_the_original_time() {
    for runtime in [Rust, Node] {
        for (point, view) in [(Point::IslandPage, "result"), (Point::Window, "dialog")] {
            let mut rig = Rig::new(runtime);
            if point == Point::Window {
                rig.unit.settings.insert("destination".into(), json!(view));
            }
            let at = Instant::now();
            let mut first = rig.request(&rig.owner());
            advance(Duration::from_secs(1)).await;
            post(&mut first);
            rig.receive(1).await;
            assert!(rig.unit.wants_to_run());
            let later = Instant::now();
            let second = rig.send();
            rig.receive(2).await;
            advance(Duration::from_secs(2)).await;
            rig.running();
            rig.unit.pump();
            assert_eq!(rig.author.commands(), [1, 2]);
            assert_eq!((rig.unit.waiting.len(), rig.unit.user_at, rig.unit.unopened), (2, Some(later), false));
            for (id, pressed) in [(1, at), (2, later)] {
                let cause = rig.unit.causes.of(Some(id));
                assert_eq!(cause.by_user, Some(pressed));
                assert!(cause.is_by_user() && cause.path.is_empty() && cause.click.is_none());
            }
            let opened = rig.opened();
            assert_eq!(opened.len(), 2);
            for (kind, target) in &opened {
                assert_eq!((*kind, target.as_str()), (point, view));
                assert!(target.is_bound() && !target.action_expired());
                assert!(target.try_enter(&rig.world.kernel, ID, point).is_some());
            }
            rig.unit.heard(br#"[{"done":{"id":2,"body":"second"}},{"done":{"id":1,"body":false}}]"#, true).await;
            assert_eq!(second.await.unwrap(), br#""second""#);
            assert_eq!(first.await.unwrap(), b"false");
            assert!(rig.unit.calm() && rig.mail.is_empty());
            advance(Duration::from_millis(7500)).await;
            assert!(opened[0].1.action_expired() && !opened[1].1.action_expired());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_delayed_poll_cannot_renew_opening_or_user_activity() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        if runtime == Node {
            rig.unit.settings.insert("destination".into(), json!("dialog"));
        }
        let pressed = Instant::now();
        let mut request = rig.request(&rig.owner());
        advance(Duration::from_secs(11)).await;
        post(&mut request);
        rig.receive(1).await;
        rig.running();
        rig.unit.pump();
        assert_eq!(rig.author.commands(), [1]);
        let cause = rig.unit.causes.of(Some(1));
        assert_eq!(cause.by_user, Some(pressed));
        assert!(!cause.is_by_user() && rig.unit.user_at.is_none() && rig.unit.unopened);
        assert!(rig.opened().is_empty());
        rig.done(1).await;
        assert_eq!(request.await.unwrap(), b"1");
    }
}

#[tokio::test(start_paused = true)]
async fn unavailable_before_receipt_or_before_encoding_never_opens_or_dispatches() {
    for runtime in [Rust, Node] {
        for queued in [false, true] {
            for case in 0..10 {
                let mut rig = Rig::new(runtime);
                rig.running();
                let pending = rig.send();
                if queued { rig.receive(1).await; }
                {
                    let mut book = lock(&rig.unit.shared.book);
                    match case {
                        0 => book.roster.plugins.get_mut(ID).unwrap().off = Some(Why::User),
                        1 => { book.roster.paused.insert(ID.into()); }
                        2 => { book.roster.missing_runtime.insert(ID.into()); }
                        3 => book.roster.plugins.get_mut(ID).unwrap().updating = Some("snapshot".into()),
                        4 => *lock(&rig.unit.status) = Status::Updating,
                        5 => rig.unit.closing = true,
                        6 => book.roster.plugins.get_mut(ID).unwrap().since += 1,
                        7 => book.roster.plugins.get_mut(ID).unwrap().folder = "elsewhere".into(),
                        8 => rig.unit.package = Some(rig.package(manifest(runtime))),
                        _ => { book.packages.insert(ID.into(), rig.package(manifest(runtime))); }
                    }
                }
                if !queued { rig.receive(0).await; }
                rig.unit.pump();
                let failure = pending.await.unwrap_err();
                assert!(failure.is(if case < 6 { Failure::NOT_READY } else { Failure::PEER_GONE }));
                assert!(rig.mail.is_empty() && rig.unit.calm() && rig.unit.next == 0);
                rig.untouched();
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_trial_or_an_unaccepted_first_look_never_admits_an_action() {
    for waiting in [false, true] {
        let mut rig = Rig::new(Node);
        rig.running();
        let pending = rig.send();
        rig.unit.trial = waiting.then(|| oneshot::channel().0);
        rig.unit.held = Some(Default::default());
        rig.receive(0).await;
        rig.unit.pump();
        assert!(pending.await.unwrap_err().is(Failure::NOT_READY));
        assert!(rig.unit.queue.is_empty() && rig.mail.is_empty());
        rig.untouched();
    }
}

#[tokio::test(start_paused = true)]
async fn full_queue_refuses_but_a_fresh_request_can_try_again_and_report_the_authors_error() {
    let mut rig = Rig::new(Rust);
    rig.running();
    for id in 7..9 { rig.unit.say(&Inbound::Cancel { id }); }
    let full = rig.send();
    rig.receive(2).await;
    assert!(full.await.unwrap_err().is("busy"));
    rig.unit.pump();
    rig.unit.heard(b"[]", true).await;
    assert!(rig.unit.calm() && rig.unit.next == 0);
    rig.untouched();
    let retried = rig.send();
    rig.receive(1).await;
    rig.unit.pump();
    assert_eq!(rig.author.commands(), [1]);
    assert_eq!(rig.opened().len(), 1);
    rig.unit.heard(br#"[{"failed":{"id":1,"failure":{"code":"denied","message":"declined"}}}]"#, true).await;
    assert_eq!(retried.await.unwrap_err(), Failure::new("denied", "declined"));
    assert!(rig.mail.is_empty() && rig.unit.calm());
}

#[tokio::test(start_paused = true)]
async fn full_batches_retain_the_request_and_only_the_original_package_can_resume_it() {
    for (from, to) in REPLACEMENTS {
        for by_bytes in [false, true] {
            for accept in [false, true] {
                let mut rig = Rig::new(from);
                if by_bytes {
                    let mut large = manifest(from);
                    large.commands[0].id = "s".repeat(fuyu_api::Parts::BODY_LIMIT);
                    large.settings_blocks[0].command = large.commands[0].id.clone();
                    rig.replace(large);
                }
                rig.running();
                let pressed = Instant::now();
                let pending = rig.send();
                rig.receive(1).await;
                if by_bytes {
                    rig.unit.say_first(&Inbound::Drive { name: "d".repeat(8192), value: 0.0, final_value: true });
                } else {
                    for id in 0..256 { rig.unit.say_first(&Inbound::Cancel { id }); }
                }
                rig.unit.pump();
                assert_eq!(rig.unit.queue.len(), 1);
                assert_eq!(rig.unit.next, 0);
                rig.unit.heard(b"[]", true).await;
                rig.untouched();
                let first = rig.author.clone();
                let candidate = rig.package(manifest(to));
                let original = rig.unit.package.replace(candidate.clone());
                rig.author = Arc::default();
                rig.running();
                rig.unit.held = Some(Default::default());
                rig.unit.pump();
                assert_eq!(rig.unit.queue.len(), 1);
                rig.untouched();
                advance(Duration::from_secs(3)).await;
                if accept {
                    rig.register(&candidate);
                    rig.unit.discard_replaced_settings_actions();
                    rig.unit.accept();
                    assert!(!rig.unit.wants_to_run());
                    rig.unit.pump();
                    assert!(pending.await.unwrap_err().is(Failure::PEER_GONE));
                    rig.untouched();
                } else {
                    rig.unit.held = None;
                    rig.unit.package = original;
                    rig.author = first.clone();
                    rig.running();
                    rig.unit.pump();
                    assert_eq!(first.commands(), [1]);
                    let name = &rig.unit.package.as_ref().unwrap().manifest.commands[0].id;
                    assert!(matches!(lock(&first.0).last(), Some(Inbound::Command { command, .. }) if command == name));
                    assert_eq!(rig.unit.user_at, Some(pressed));
                    assert_eq!(rig.opened().len(), 1);
                    rig.done(1).await;
                    assert_eq!(pending.await.unwrap(), b"1");
                }
                assert!(rig.unit.calm() && rig.mail.is_empty());
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn cancellation_or_timeout_before_dispatch_cannot_open_even_if_the_cancel_is_still_in_mail() {
    for stage in 0..3 {
        let mut rig = Rig::new(Rust);
        let request = rig.send();
        if stage > 0 { rig.receive(1).await; }
        if stage == 2 {
            assert!(request.await.unwrap_err().is(Failure::TIMEOUT));
        } else {
            drop(request);
        }
        if stage == 0 { rig.receive(0).await; }
        rig.running();
        rig.unit.pump();
        assert!(rig.unit.calm() && rig.unit.next == 0);
        rig.untouched();
        rig.unit.hear(rig.mail.try_recv().unwrap()).await;
        assert!(rig.mail.is_empty() && rig.unit.calm());
    }
}

#[tokio::test]
async fn cancelling_after_dispatch_only_cancels_that_request() {
    let mut rig = Rig::new(Node);
    let first = rig.send();
    rig.receive(1).await;
    let second = rig.send();
    rig.receive(2).await;
    rig.running();
    rig.unit.pump();
    drop(first);
    rig.unit.hear(rig.mail.try_recv().unwrap()).await;
    rig.done(2).await;
    assert_eq!(second.await.unwrap(), b"2");
    rig.unit.pump();
    assert!(matches!(&lock(&rig.author.0)[..], [
        Inbound::Command { id: 1, .. }, Inbound::Command { id: 2, .. }, Inbound::Cancel { id: 1 }
    ]));
    assert_eq!(rig.opened().len(), 2);
    assert!(rig.unit.waiting.is_empty() && rig.mail.is_empty());
}

#[tokio::test]
async fn a_later_transfer_can_invalidate_an_already_encoded_action_before_the_batch_leaves() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let mut installed = manifest(runtime);
        let mut receiver = Command::new("receive".into(), Default::default());
        receiver.accepts.push("text".into());
        installed.commands.push(receiver);
        rig.replace(installed);
        rig.running();
        let pending = rig.send();
        rig.receive(1).await;
        let target = Arc::downgrade(rig.unit.package.as_ref().unwrap());
        let shared = rig.unit.shared.clone();
        let kernel = rig.world.kernel.clone();
        let mut transfer = Box::pin(kernel.dispatch(
            (ID, target), "receive", "text", json!({"text": "example"}), (fuyu_api::Caller::new(), None),
            move || {
                lock(&shared.book).roster.paused.insert(ID.into());
                Ok(())
            },
        ));
        assert!(transfer.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
        rig.receive(2).await;
        rig.unit.pump();
        assert!(pending.await.unwrap_err().is(Failure::NOT_READY));
        let id = {
            let batch = lock(&rig.author.0);
            let [Inbound::Command { id, command, input: Some(_) }] = &batch[..] else { panic!() };
            assert_eq!(command, "receive");
            *id
        };
        assert!(rig.unit.user_at.is_none() && rig.unit.unopened && rig.opened().is_empty());
        assert!(rig.unit.causes.of(Some(1)).by_user.is_none());
        rig.done(id).await;
        transfer.await.unwrap();
        assert!(rig.unit.calm() && rig.mail.is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn the_unit_honors_the_timeout_even_when_the_waiter_has_not_polled_again() {
    for queued in [false, true] {
        let mut rig = Rig::new(Node);
        let pending = rig.send();
        if queued { rig.receive(1).await; }
        advance(rig.unit.shared.limits.ask).await;
        if !queued { rig.receive(0).await; }
        rig.running();
        rig.unit.pump();
        assert!(pending.await.unwrap_err().is(Failure::TIMEOUT));
        assert!(rig.unit.calm() && rig.unit.next == 0);
        rig.untouched();
    }
}
