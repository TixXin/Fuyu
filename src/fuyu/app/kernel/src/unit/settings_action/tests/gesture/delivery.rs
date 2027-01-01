use super::*;

#[tokio::test]
async fn a_full_queue_or_a_dropped_waiter_cannot_open_or_credit_a_gesture() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::bar(runtime);
        rig.running();
        for id in 7..9 { rig.unit.say(&Inbound::Cancel { id }); }
        let full = rig.gesture();
        rig.receive(2).await;
        assert!(full.await.unwrap_err().is("busy"));
        rig.unit.pump();
        rig.unit.heard(b"[]", true).await;
        rig.untouched();
        let cancelled = rig.gesture();
        rig.receive(1).await;
        drop(cancelled);
        rig.unit.pump();
        rig.unit.hear(rig.mail.try_recv().unwrap()).await;
        assert!(rig.mail.is_empty() && rig.unit.calm());
        rig.untouched();
    }
}

#[tokio::test(start_paused = true)]
async fn count_and_byte_limits_keep_the_same_gesture_until_the_batch_fits() {
    for runtime in [Rust, Node] {
        for bytes in [false, true] {
            for replace in [false, true] {
                let mut rig = Rig::bar(runtime);
                let mut installed = bar_manifest(runtime);
                let id = if bytes { "x".repeat(fuyu_api::Parts::BODY_LIMIT) } else { COMMAND.into() };
                installed.commands[0].id.clone_from(&id);
                rig.replace(installed);
                rig.running();
                let pressed = Instant::now();
                let request = rig.world.kernel.bar_gesture(ID, &id).unwrap();
                rig.receive(1).await;
                if bytes {
                    rig.unit.say_first(&Inbound::Drive { name: "y".repeat(8192), value: 0.0, final_value: true });
                } else {
                    for id in 0..256 { rig.unit.say_first(&Inbound::Cancel { id }); }
                }
                rig.unit.pump();
                assert_eq!((rig.unit.queue.len(), rig.unit.next), (1, 0));
                assert_eq!(lock(&rig.author.0).len(), if bytes { 1 } else { 256 });
                rig.untouched();
                rig.unit.heard(b"[]", true).await;
                advance(Duration::from_secs(2)).await;
                if replace {
                    let current = rig.unit.package.as_ref().unwrap();
                    rig.register(&Arc::new((**current).clone()));
                }
                rig.unit.pump();
                if replace {
                    assert!(request.await.unwrap_err().is(Failure::PEER_GONE));
                    rig.untouched();
                } else {
                    assert_eq!(rig.author.commands(), [1]);
                    assert_eq!(rig.unit.user_at, Some(pressed));
                    assert_eq!(rig.opened().len(), 1);
                    rig.done(1).await;
                    assert!(request.await.unwrap().is_none());
                }
                assert!(rig.unit.calm() && rig.mail.is_empty());
            }
        }
    }
}

#[tokio::test]
async fn a_replacement_after_encoding_only_removes_the_gesture_from_the_batch() {
    for (from, to) in REPLACEMENTS {
        let mut rig = Rig::bar(from);
        let mut installed = bar_manifest(from);
        let mut receive = Command::new("receive".into(), Default::default());
        receive.accepts.push("text".into());
        installed.commands.push(receive);
        rig.replace(installed);
        rig.running();
        let request = rig.gesture();
        rig.receive(1).await;
        let target = Arc::downgrade(rig.unit.package.as_ref().unwrap());
        let shared = rig.unit.shared.clone();
        let replacement = rig.package(bar_manifest(to));
        let kernel = rig.world.kernel.clone();
        let mut transfer = Box::pin(kernel.dispatch(
            (ID, target), "receive", "text", json!({"text": "example"}), (fuyu_api::Caller::new(), None),
            move || {
                let mut book = lock(&shared.book);
                book.roster.plugins.get_mut(ID).unwrap().runtime = to;
                book.packages.insert(ID.into(), replacement.clone());
                Ok(())
            },
        ));
        assert!(transfer.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
        rig.receive(2).await;
        rig.unit.pump();
        assert!(request.await.unwrap_err().is(Failure::PEER_GONE));
        assert!(matches!(&lock(&rig.author.0)[..],
            [Inbound::Command { id: 2, command, input: Some(_) }] if command == "receive"
        ));
        assert!(rig.unit.causes.of(Some(1)).by_user.is_none());
        assert!(rig.unit.user_at.is_none() && rig.unit.unopened && rig.opened().is_empty());
        rig.done(2).await;
        transfer.await.unwrap();
        assert!(rig.unit.calm() && rig.mail.is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn disabled_paused_rewired_or_expired_before_delivery_never_reaches_the_author() {
    for runtime in [Rust, Node] {
        for queued in [false, true] {
            for case in 0..5 {
                let mut rig = Rig::bar(runtime);
                let request = rig.gesture();
                if queued { rig.receive(1).await; }
                let (tx, mailbox) = mpsc::unbounded_channel();
                match case {
                    0 => lock(&rig.unit.shared.book).roster.plugins.get_mut(ID).unwrap().off = Some(Why::User),
                    1 => { lock(&rig.unit.shared.book).roster.paused.insert(ID.into()); }
                    2 => lock(&rig.unit.shared.book).units.get_mut(ID).unwrap().tx = tx,
                    3 => rig.unit.closing = true,
                    _ => advance(rig.unit.shared.limits.ask).await,
                }
                if !queued { rig.receive(0).await; }
                rig.running();
                rig.unit.pump();
                let error = request.await.unwrap_err();
                assert!(error.is(match case {
                    2 => Failure::PEER_GONE,
                    4 => Failure::TIMEOUT,
                    _ => Failure::NOT_READY,
                }));
                assert!(mailbox.is_empty() && rig.mail.is_empty() && rig.unit.calm());
                rig.untouched();
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_late_batch_loses_user_authority_and_cannot_open_a_page() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::bar(runtime);
        let at = Instant::now();
        let pending = rig.gesture();
        rig.receive(1).await;
        advance(Duration::from_secs(11)).await;
        rig.running();
        rig.unit.pump();
        assert_eq!(rig.author.commands(), [1]);
        let cause = rig.unit.causes.of(Some(1));
        assert_eq!(cause.by_user, Some(at));
        assert!(!cause.is_by_user() && rig.unit.user_at.is_none() && rig.unit.unopened);
        assert!(rig.opened().is_empty());
        rig.done(1).await;
        assert!(pending.await.unwrap().is_none());
    }
}
