use std::task::{Context, Waker};

use fuyu_api::Caller;
use serde_json::json;

use super::*;

#[tokio::test(start_paused = true)]
async fn sleeping_and_starting_keep_the_press_time_and_do_not_renew_it() {
    for runtime in [Rust, Node] {
        for at in surfaces() {
            let by = Instant::now() + Duration::from_secs(180);
            for phase in [Phase::Idle, Phase::Launching, Phase::Starting { by },
                Phase::Stopping { by, then: After::Idle }, Phase::Stopping { by, then: After::Afresh }]
            {
                let mut rig = Rig::new(runtime);
                let window = WindowIdentity::new();
                let send = rig.bind(&at, &window);
                let pressed = Instant::now();
                advance(Duration::from_secs(4)).await;
                send(&back(), pressed).unwrap();
                if matches!(phase, Phase::Starting { .. }) {
                    rig.unit.show(Status::Starting);
                    rig.unit.held = Some(Default::default());
                }
                rig.unit.phase = phase;
                rig.receive(1).await;
                rig.unit.pump();
                assert!(rig.unit.wants_to_run());
                advance(Duration::from_secs(7)).await;
                rig.unit.held = None;
                let receiver = rig.run();
                rig.unit.pump();
                rig.received(&receiver, &at, &back(), pressed);
                assert!(rig.unit.unopened && rig.unit.user_at.is_none());
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn both_batch_limits_defer_the_action_without_spending_it_or_losing_its_owner() {
    for runtime in [Rust, Node] {
        for bytes in [false, true] {
            for replace in [false, true] {
                let mut rig = Rig::new(runtime);
                let receiver = rig.run();
                let window = WindowIdentity::new();
                let at = &surfaces()[if bytes { 2 } else { 0 }];
                let action = if bytes { Action::of(&"x".repeat(BATCH_LIMIT - 8192)) } else { back() };
                let pressed = Instant::now();
                rig.bind(at, &window)(&action, pressed).unwrap();
                rig.receive(1).await;
                if bytes {
                    rig.unit.say_first(&Inbound::Drive { name: "y".repeat(8192), value: 0.0, final_value: true });
                } else {
                    for id in 0..256 { rig.unit.say_first(&Inbound::Cancel { id }); }
                }
                rig.unit.pump();
                let first = receiver.one();
                assert_eq!(first.len(), if bytes { 1 } else { 256 });
                assert!(first.iter().all(|msg| matches!(msg, Inbound::Drive { .. } | Inbound::Cancel { .. })));
                assert_eq!((rig.unit.next, rig.unit.queue.len()), (0, 1));
                rig.untouched();
                rig.unit.heard(b"[]", true).await;
                advance(Duration::from_secs(2)).await;
                if replace { rig.replace(runtime); }
                rig.unit.pump();
                if replace {
                    assert!(receiver.empty() && rig.unit.calm());
                    rig.untouched();
                } else {
                    rig.received(&receiver, at, &action, pressed);
                }
            }
        }
    }
}

#[tokio::test]
async fn invalid_targets_busy_mail_and_full_queues_never_grant_user_credit() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let receiver = rig.run();
        let id = &rig.unit.id;
        let owner = rig.owner();
        let window = WindowIdentity::new();
        for at in [Surface::page("other"), Surface::page("main").with_instance(Some("left".into())),
            Surface::new(Point::Widget, "main"), Surface::new(Point::Window, "panel#"),
            Surface::new(Point::Window, "panel#x#y"), Surface::new(Point::Window, "wrong#left")]
        {
            let source = (at.point == Point::Window).then(|| window.source());
            assert!(rig.kernel.bind_escape(id, &owner, at, source).is_none());
        }
        assert!(rig.kernel.bind_escape(id, &owner, Surface::new(Point::Window, "panel"), None).is_none());
        let send = rig.bind(&Surface::page("main"), &window);
        let now = Instant::now();
        assert_eq!(send(&Action::new("bad".into()), now), Err(Stale));
        {
            let _busy = lock(&rig.unit.shared.book);
            assert_eq!(send(&back(), now), Err(NotQueued));
        }
        assert!(rig.mail.is_empty());
        for id in 0..2 { rig.unit.say(&Inbound::Cancel { id }); }
        send(&back(), now).unwrap();
        rig.receive(2).await;
        rig.unit.pump();
        assert!(matches!(&receiver.one()[..], [Inbound::Cancel { .. }, Inbound::Cancel { .. }]));
        rig.unit.heard(b"[]", true).await;
        send(&Action::of(&"x".repeat(BATCH_LIMIT)), now).unwrap();
        rig.receive(1).await;
        rig.unit.pump();
        assert!(receiver.empty() && rig.unit.calm());
        rig.untouched();
    }
}

#[tokio::test(start_paused = true)]
async fn accepting_a_trial_discards_the_original_queue_but_restoring_the_same_package_keeps_it() {
    for runtime in [Rust, Node] {
        for accept in [false, true] {
            let mut rig = Rig::new(runtime);
            let window = WindowIdentity::new();
            let at = &surfaces()[0];
            let pressed = Instant::now();
            let send = rig.bind(at, &window);
            send(&back(), pressed).unwrap();
            rig.receive(1).await;
            let original = rig.unit.package.as_ref().unwrap().clone();
            let candidate = Arc::new((*original).clone());
            rig.unit.package = Some(candidate.clone());
            rig.unit.held = Some(Default::default());
            let trial = rig.run();
            rig.unit.pump();
            assert!(trial.empty() && rig.unit.wants_to_run());
            advance(Duration::from_secs(2)).await;
            if accept {
                lock(&rig.unit.shared.book).packages.insert(rig.unit.id.clone(), candidate);
                rig.unit.accept();
                assert!(!rig.unit.wants_to_run());
                rig.unit.pump();
                assert_eq!(send(&back(), Instant::now()), Err(Stale));
                rig.untouched();
            } else {
                rig.unit.end_run(false).await;
                rig.unit.package = Some(original);
                let restored = rig.run();
                rig.unit.pump();
                rig.received(&restored, at, &back(), pressed);
            }
            assert!(trial.empty() && rig.mail.is_empty());
        }
    }
}

#[tokio::test]
async fn replacing_after_encoding_removes_only_the_escape_from_the_batch() {
    for runtime in [Rust, Node] {
        for at in surfaces() {
            let mut rig = Rig::new(runtime);
            let receiver = rig.run();
            let window = WindowIdentity::new();
            rig.bind(&at, &window)(&back(), Instant::now()).unwrap();
            rig.receive(1).await;
            let original = rig.unit.package.as_ref().unwrap().clone();
            let shared = rig.unit.shared.clone();
            let id = rig.unit.id.clone();
            let mut transfer = Box::pin(rig.kernel.dispatch(
                (&id, Arc::downgrade(&original)), "receive", "text", json!({"text": "sample"}),
                (Caller::new(), None), move || {
                    lock(&shared.book).packages.insert(original.id.clone(), Arc::new((*original).clone()));
                    Ok(())
                },
            ));
            assert!(transfer.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
            rig.unit.hear(rig.mail.try_recv().unwrap()).await;
            rig.unit.pump();
            let batch = receiver.one();
            let [Inbound::Command { id, command, .. }] = &batch[..] else { panic!("应只交出命令") };
            assert_eq!(command, "receive");
            rig.untouched();
            let answer = json!([{"done": {"id": id, "body": null}}]);
            rig.unit.heard(&serde_json::to_vec(&answer).unwrap(), true).await;
            transfer.await.unwrap();
            assert!(receiver.empty() && rig.unit.calm() && rig.mail.is_empty());
        }
    }
}
