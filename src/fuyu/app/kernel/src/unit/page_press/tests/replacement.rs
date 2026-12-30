use super::*;

#[tokio::test(start_paused = true)]
async fn same_version_reinstall_or_runtime_change_cannot_take_a_press_at_any_stage() {
    enum Swap { BeforePost, InMail, InQueue, Delivered }
    for (before, after) in UPDATES {
        for at in surfaces() {
            for swap in [Swap::BeforePost, Swap::InMail, Swap::InQueue, Swap::Delivered] {
                let mut rig = Rig::new(before);
                let old = Author::running(&mut rig.unit);
                let first = rig.owner();
                let original = Arc::downgrade(rig.unit.package.as_ref().unwrap());
                let send = rig.bind(&at);
                let pressed = Instant::now();
                if !matches!(swap, Swap::BeforePost) {
                    assert!(send(input(json!(false)), SEAL.into(), pressed));
                    assert_eq!(rig.mail.len(), 1);
                }
                if matches!(swap, Swap::InQueue | Swap::Delivered) {
                    rig.receive(1).await;
                }
                if matches!(swap, Swap::Delivered) {
                    rig.unit.pump();
                    let batch = old.one();
                    assert_eq!(batch.len(), 1);
                    rig.expect(&batch[0], &at, pressed, json!(false), SEAL);
                    rig.unit.end_run(false).await;
                }
                let replacement = package(&rig.unit, after);
                register(&rig.unit, replacement.clone());
                rig.unit.package = Some(replacement);
                let next = Author::running(&mut rig.unit);
                assert!(original.upgrade().is_none());
                assert!(!send(input(json!(false)), SEAL.into(), pressed));
                assert!(rig.kernel.bind_page_press(&rig.unit.id, &first, at.clone()).is_none());
                if matches!(swap, Swap::InMail) { rig.receive(0).await; }
                rig.unit.pump();
                assert!(rig.mail.is_empty() && rig.unit.calm() && old.empty() && next.empty());
                if !matches!(swap, Swap::Delivered) {
                    assert_eq!(rig.unit.next, 0);
                    rig.untouched();
                }
                let new = rig.bind(&at);
                advance(Duration::from_millis(50)).await;
                let now = Instant::now();
                assert!(new(input(json!("")), String::new(), now));
                rig.unit.hear(rig.mail.try_recv().unwrap()).await;
                assert_eq!(rig.unit.queue.len(), 1);
                rig.unit.pump();
                let batch = next.one();
                assert_eq!(batch.len(), 1);
                rig.expect(&batch[0], &at, now, json!(""), "");
            }
        }
    }
}

#[tokio::test]
async fn lost_entities_channels_and_pending_updates_are_rechecked_in_mail_and_in_queue() {
    enum Lost { Entity, Channel, Since, Registered, Active, Updating, Trial }
    for runtime in [Rust, Node] {
        for queued in [false, true] {
            for lost in [Lost::Entity, Lost::Channel, Lost::Since, Lost::Registered, Lost::Active, Lost::Updating, Lost::Trial] {
                let mut rig = Rig::new(runtime);
                let author = Author::running(&mut rig.unit);
                let at = surfaces()[4].clone();
                let send = rig.bind(&at);
                assert!(send(input(json!(false)), SEAL.into(), Instant::now()));
                if queued { rig.receive(1).await; }
                let id = rig.unit.id.clone();
                let (tx, other) = mpsc::unbounded_channel();
                let shared = rig.unit.shared.clone();
                let copy = Arc::new(rig.unit.package.as_deref().unwrap().clone());
                let _reopened;
                match lost {
                    Lost::Entity => {
                        drop(send);
                        _reopened = rig.bind(&at);
                    }
                    Lost::Channel => lock(&shared.book).units.get_mut(&id).unwrap().tx = tx,
                    Lost::Since => lock(&shared.book).roster.plugins.get_mut(&*id).unwrap().since += 1,
                    Lost::Registered => register(&rig.unit, copy),
                    Lost::Active => rig.unit.package = Some(copy),
                    Lost::Updating => lock(&shared.book).roster.plugins.get_mut(&*id).unwrap().updating = Some("b".into()),
                    Lost::Trial => rig.unit.trial = Some(oneshot::channel().0),
                }
                if !queued { rig.receive(0).await; }
                rig.unit.pump();
                assert!(rig.unit.calm() && author.empty() && rig.mail.is_empty() && other.is_empty());
                rig.untouched();
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn resting_and_trying_a_new_copy_is_different_from_a_wake_or_rollback() {
    for (before, after) in UPDATES {
        for at in [surfaces()[0].clone(), surfaces()[3].clone()] {
            for rollback in [true, false] {
                let mut rig = Rig::new(before);
                let old = Author::running(&mut rig.unit);
                let send = rig.bind(&at);
                let pressed = Instant::now();
                assert!(send(input(json!("原文")), SEAL.into(), pressed));
                rig.receive(1).await;
                assert!(send(input(json!("休整前投信")), SEAL.into(), pressed));
                assert_eq!(rig.mail.len(), 1);
                let (done, _) = oneshot::channel();
                rig.unit.rest(Some(Duration::ZERO), done);
                rig.unit.tick().await;
                rig.unit.pump();
                assert!(matches!(&old.one()[..], [Inbound::Stop { .. }]));
                rig.unit.stopped_with(fuyu_api::raw(&())).await;
                assert!(matches!(rig.unit.phase, Phase::Resting));
                rig.receive(1).await;
                assert!(!send(input(json!("休整中")), SEAL.into(), Instant::now()));
                assert!(rig.mail.is_empty());
                let candidate = package(&rig.unit, after);
                let original = rig.unit.package.replace(candidate.clone());
                rig.unit.held = Some(Default::default());
                let trial = Author::running(&mut rig.unit);
                assert!(send(input(json!("试装中")), SEAL.into(), Instant::now()));
                rig.receive(1).await;
                rig.unit.pump();
                assert!(trial.empty() && rig.unit.wants_to_run());
                advance(Duration::from_secs(2)).await;
                if rollback {
                    rig.unit.end_run(false).await;
                    rig.unit.package = original;
                    let restored = Author::running(&mut rig.unit);
                    rig.unit.pump();
                    let batch = restored.one();
                    assert_eq!(batch.len(), 1);
                    rig.expect(&batch[0], &at, pressed, json!("原文"), SEAL);
                    assert!(!rig.unit.user_at.is_some_and(is_fresh));
                } else {
                    register(&rig.unit, candidate);
                    rig.unit.accept();
                    assert!(!rig.unit.wants_to_run());
                    rig.unit.pump();
                    rig.untouched();
                }
                assert!(old.empty() && trial.empty() && rig.unit.queue.is_empty() && rig.mail.is_empty());
            }
        }
    }
}
