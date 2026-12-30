use std::task::{Context, Waker};

use fuyu_api::Caller;

use super::*;

#[tokio::test(start_paused = true)]
async fn full_queue_and_oversized_values_never_credit_a_press() {
    for runtime in [Rust, Node] {
        for at in [surfaces()[2].clone(), surfaces()[4].clone()] {
            let mut rig = Rig::new(runtime);
            let author = Author::running(&mut rig.unit);
            let send = rig.bind(&at);
            for id in 0..2 { rig.unit.say(&Inbound::Cancel { id }); }
            assert!(send(input(json!(false)), SEAL.into(), Instant::now()));
            assert_eq!(rig.mail.len(), 1);
            rig.receive(2).await;
            rig.unit.pump();
            let batch = author.one();
            assert_eq!(batch.len(), 2);
            assert!(batch.iter().all(|msg| matches!(msg, Inbound::Cancel { .. })));
            rig.unit.heard(b"[]", true).await;
            assert!(send(input(json!("x".repeat(BATCH_LIMIT))), SEAL.into(), Instant::now()));
            rig.receive(1).await;
            rig.unit.pump();
            assert!(author.empty() && rig.unit.calm() && rig.mail.is_empty());
            assert_eq!(rig.unit.next, 0);
            rig.untouched();
            advance(Duration::from_secs(12)).await;
            let now = Instant::now();
            assert!(send(input(json!(0)), String::new(), now));
            rig.receive(1).await;
            rig.unit.pump();
            let batch = author.one();
            assert_eq!(batch.len(), 1);
            rig.expect(&batch[0], &at, now, json!(0), "");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn sleeping_and_starting_keep_the_original_time_without_extending_either_deadline() {
    for runtime in [Rust, Node] {
        for at in [surfaces()[1].clone(), surfaces()[3].clone()] {
            let by = Instant::now() + Duration::from_secs(120);
            for phase in [Phase::Idle, Phase::Launching, Phase::Starting { by },
                Phase::Stopping { by, then: After::Idle }, Phase::Stopping { by, then: After::Afresh }]
            {
                let mut rig = Rig::new(runtime);
                let send = rig.bind(&at);
                let pressed = Instant::now();
                advance(Duration::from_secs(5)).await;
                assert!(send(input(json!(false)), SEAL.into(), pressed));
                if matches!(phase, Phase::Starting { .. }) {
                    rig.unit.show(Status::Starting);
                    rig.unit.held = Some(Default::default());
                }
                rig.unit.phase = phase;
                advance(Duration::from_secs(3)).await;
                rig.receive(1).await;
                assert!(rig.unit.wants_to_run());
                advance(Duration::from_secs(3)).await;
                rig.unit.held = None;
                let author = Author::running(&mut rig.unit);
                rig.unit.pump();
                let batch = author.one();
                assert_eq!(batch.len(), 1);
                rig.expect(&batch[0], &at, pressed, json!(false), SEAL);
                assert!(rig.unit.unopened && rig.unit.user_at.is_none());
                rig.unit.end_run(false).await;
                let again = Author::running(&mut rig.unit);
                rig.unit.pump();
                assert!(author.empty() && again.empty() && rig.unit.calm());
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn count_and_byte_limits_defer_without_losing_the_binding_or_refreshing_the_time() {
    enum Next { Same, Replaced, Closed }
    for runtime in [Rust, Node] {
        for bytes in [false, true] {
            for next in [Next::Same, Next::Replaced, Next::Closed] {
                let mut rig = Rig::new(runtime);
                let author = Author::running(&mut rig.unit);
                let at = surfaces()[if bytes { 4 } else { 0 }].clone();
                let send = rig.bind(&at);
                let pressed = Instant::now();
                let value = if bytes { json!("x".repeat(fuyu_api::Parts::BODY_LIMIT)) } else { json!(false) };
                assert!(send(input(value.clone()), SEAL.into(), pressed));
                rig.receive(1).await;
                if bytes {
                    rig.unit.say_first(&Inbound::Drive { name: "y".repeat(8192), value: 0.0, final_value: true });
                } else {
                    for id in 0..256 { rig.unit.say_first(&Inbound::Cancel { id }); }
                }
                rig.unit.pump();
                let batch = author.one();
                assert_eq!(batch.len(), if bytes { 1 } else { 256 });
                assert!(batch.iter().all(|msg| matches!(msg, Inbound::Cancel { .. } | Inbound::Drive { .. })));
                assert_eq!((rig.unit.queue.len(), rig.unit.next), (1, 0));
                rig.untouched();
                rig.unit.heard(b"[]", true).await;
                advance(Duration::from_secs(2)).await;
                match next {
                    Next::Same => {}
                    Next::Replaced => register(&rig.unit, package(&rig.unit, runtime)),
                    Next::Closed => drop(send),
                }
                rig.unit.pump();
                assert!(rig.unit.queue.is_empty() && rig.mail.is_empty());
                if matches!(next, Next::Same) {
                    let batch = author.one();
                    assert_eq!(batch.len(), 1);
                    rig.expect(&batch[0], &at, pressed, value, SEAL);
                    assert_eq!(rig.unit.user_at, Some(pressed));
                    assert!(!is_fresh(pressed));
                } else {
                    assert!(author.empty() && rig.unit.calm());
                    rig.untouched();
                }
            }
        }
    }
}

#[tokio::test]
async fn losing_the_page_during_batch_preparation_only_removes_its_encoded_message() {
    for runtime in [Rust, Node] {
        for replace in [false, true] {
            let mut rig = Rig::new(runtime);
            let author = Author::running(&mut rig.unit);
            let send = rig.bind(&surfaces()[0]);
            assert!(send(input(json!(false)), SEAL.into(), Instant::now()));
            rig.receive(1).await;
            let original = rig.unit.package.as_ref().unwrap().clone();
            let shared = rig.unit.shared.clone();
            let id = rig.unit.id.clone();
            let page = Arc::new(Mutex::new(Some(send)));
            let current = page.clone();
            let mut transfer = Box::pin(rig.kernel.dispatch(
                (&id, Arc::downgrade(&original)), "receive", "text", json!({"text": "sample"}),
                (Caller::new(), None), move || {
                    if replace {
                        lock(&shared.book).packages.insert(original.id.clone(), Arc::new((*original).clone()));
                    } else {
                        lock(&current).take();
                    }
                    Ok(())
                },
            ));
            assert!(transfer.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
            rig.unit.hear(rig.mail.try_recv().unwrap()).await;
            assert_eq!(rig.unit.queue.len(), 2);
            rig.unit.pump();
            let batch = author.one();
            let [Inbound::Command { id, command, .. }] = &batch[..] else { panic!("应只交出命令") };
            assert_eq!(command, "receive");
            assert_eq!(*id, 2);
            assert_eq!(lock(&page).is_some(), replace);
            rig.untouched();
            let answer = json!([{"done": {"id": id, "body": null}}]);
            rig.unit.heard(&serde_json::to_vec(&answer).unwrap(), true).await;
            transfer.await.unwrap();
            assert!(author.empty() && rig.unit.calm() && rig.mail.is_empty());
        }
    }
}
