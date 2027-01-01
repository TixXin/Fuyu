use std::sync::{Arc, Mutex};

use fuyu_api::{
    Closed, Inbound, Outbound, PluginRuntime::{self, Node, Rust}, Point, Start, Surface, raw,
    view::{Line, Span},
};
use tokio::{sync::{mpsc, oneshot}, time::Instant};

use crate::{
    BATCH_LIMIT, Kernel, Running, Status, copy::Run, lock,
    unit::{Msg, Phase, Unit, pump::tests::setup},
};

mod slots;

#[derive(Default)]
struct Recorder(Mutex<Vec<Inbound>>);

impl Running for Recorder {
    fn stop(&self) {}

    fn turn(&self, count: u32, batch: Vec<u8>) {
        assert!(batch.len() <= BATCH_LIMIT);
        let messages: Vec<Inbound> = serde_json::from_slice(&batch).unwrap();
        assert_eq!(messages.len(), count as usize);
        lock(&self.0).extend(messages);
    }
}

fn start(unit: &mut Unit) -> Arc<Recorder> {
    unit.run += 1;
    let run = Run::new(unit.package.clone().unwrap(), &unit.status, unit.run);
    lock(&unit.shared.launched).insert(unit.id.clone(), Arc::new(run));
    let recorder = Arc::new(Recorder::default());
    unit.copy = Some(recorder.clone());
    unit.phase = Phase::Running;
    unit.show(Status::Running);
    recorder
}

fn running(runtime: PluginRuntime) -> (Kernel, Unit, mpsc::UnboundedReceiver<Msg>, Arc<Recorder>) {
    let (kernel, mut unit, mail) = setup(runtime);
    let recorder = start(&mut unit);
    (kernel, unit, mail, recorder)
}

fn at(instance: &str) -> Surface {
    Surface::new(Point::Line, "progress").with_instance(Some(instance.into()))
}

fn post(unit: &mut Unit, surface: &Surface) -> u64 {
    let line = Line::new().with_spans(vec![Span::new("八秒")]).with_ttl_ms(8000);
    unit.obey(Outbound::Put { surface: surface.clone(), content: raw(&line).unwrap() });
    unit.shared.board.at(Point::Line).into_iter()
        .find(|item| item.surface == *surface).unwrap().revision
}

fn expired(message: &Inbound, at: &Surface) -> bool {
    matches!(message, Inbound::Closed { surface, why: Closed::Expired } if surface == at)
}

#[tokio::test]
async fn only_the_selected_instance_and_revision_close_once_without_taking_a_request_number() {
    for runtime in [Rust, Node] {
        let (k, mut u, mut mail, runner) = running(runtime);
        let (a, b) = (at("one"), at("two#three"));
        let old = post(&mut u, &a);
        let revision = post(&mut u, &b);
        assert!(!k.close_line(&u.id, b.clone(), old, Closed::Expired));
        assert!(!k.close_line(&u.id, a.clone(), revision, Closed::Expired));
        assert!(!k.close_line(&u.id, b.clone(), revision, Closed::Dismissed));
        assert!(!k.close_line(&u.id, Surface::page("progress"), revision, Closed::Expired));
        assert!(mail.is_empty());
        assert!(k.close_line(&u.id, b.clone(), revision, Closed::Expired));
        assert!(!k.close_line(&u.id, b.clone(), revision, Closed::Expired));
        let left = k.placed(Point::Line);
        assert_eq!(left.len(), 1);
        assert_eq!((&left[0].surface, left[0].revision), (&a, old));
        assert_eq!(mail.len(), 1);
        u.hear(mail.try_recv().unwrap()).await;
        assert_eq!(u.queue.len(), 1);
        u.obey(Outbound::Remove { surface: a });
        assert!(!k.0.board.holds(&u.id));
        u.pump();
        assert!(matches!(&lock(&runner.0)[..], [message] if expired(message, &b)));
        assert_eq!((u.next, u.user_at, u.unopened), (0, None, true));
        u.heard(b"[]", true).await;
        assert!(u.calm() && mail.is_empty());
    }
}

#[derive(Clone, Copy, Debug)]
enum Change {
    Withdraw,
    Repost,
    InstalledPackage,
    ActivePackage,
    SameRunNumber,
    Mailbox,
    Updating,
}

#[tokio::test]
async fn both_receipt_and_dispatch_reject_obsolete_lines_without_losing_other_messages() {
    for runtime in [Rust, Node] {
        for queued in [false, true] {
            for change in [
                Change::Withdraw, Change::Repost, Change::InstalledPackage, Change::ActivePackage,
                Change::SameRunNumber, Change::Mailbox, Change::Updating,
            ] {
                let (k, mut u, mut mail, runner) = running(runtime);
                let surface = at("left");
                let revision = post(&mut u, &surface);
                assert!(k.close_line(&u.id, surface.clone(), revision, Closed::Expired));
                assert_eq!(mail.len(), 1);
                if queued {
                    u.hear(mail.try_recv().unwrap()).await;
                    assert_eq!(u.queue.len(), 1);
                }
                let (tx, other) = mpsc::unbounded_channel();
                match change {
                    Change::Withdraw => u.obey(Outbound::Remove { surface }),
                    Change::Repost => assert!(post(&mut u, &surface) > revision),
                    Change::InstalledPackage => {
                        let new = Arc::new(u.package.as_deref().unwrap().clone());
                        lock(&k.0.book).packages.insert(u.id.clone(), new);
                    }
                    Change::ActivePackage => u.package = u.package.as_deref().cloned().map(Arc::new),
                    Change::SameRunNumber => {
                        let new = Run::new(u.package.clone().unwrap(), &u.status, u.run);
                        lock(&k.0.launched).insert(u.id.clone(), Arc::new(new));
                    }
                    Change::Mailbox => lock(&k.0.book).units.get_mut(&u.id).unwrap().tx = tx,
                    Change::Updating => {
                        lock(&k.0.book).roster.plugins.get_mut(&*u.id).unwrap().updating = Some("b".into());
                    }
                }
                if !queued {
                    u.hear(mail.try_recv().unwrap()).await;
                    assert!(u.queue.is_empty(), "{change:?}");
                }
                u.say(&Inbound::Cancel { id: 77 });
                u.pump();
                assert!(matches!(&lock(&runner.0)[..], [Inbound::Cancel { id: 77 }]), "{change:?}");
                assert!(u.queue.is_empty() && mail.is_empty() && other.is_empty());
            }
        }
    }
}

#[tokio::test]
async fn a_message_in_flight_cannot_join_the_next_start_or_a_restarted_copy() {
    for runtime in [Rust, Node] {
        for trial in [false, true] {
            let (k, mut u, mut mail, first) = running(runtime);
            let surface = at("one");
            let revision = post(&mut u, &surface);
            let owner = Arc::downgrade(u.package.as_ref().unwrap());
            assert!(k.close_line(&u.id, surface, revision, Closed::Expired));
            u.end_run(false).await;
            if trial {
                let next = Arc::new(u.package.as_deref().unwrap().clone());
                u.package = Some(next.clone());
                lock(&k.0.book).packages.insert(u.id.clone(), next);
                assert!(owner.upgrade().is_none());
            }
            let second = start(&mut u);
            if trial {
                u.held = Some(Default::default());
                u.phase = Phase::Starting { by: Instant::now() + k.0.limits.start };
                u.show(Status::Updating);
            }
            u.hear(mail.try_recv().unwrap()).await;
            assert!(u.queue.is_empty());
            u.say_first(&Inbound::Start(Box::new(Start::new(1))));
            u.pump();
            assert!(matches!(&lock(&second.0)[..], [Inbound::Start(_)]));
            assert!(lock(&first.0).is_empty() && mail.is_empty());
        }
    }
}

#[tokio::test]
async fn rest_needs_no_extra_message_to_stop_with_only_an_expiry_pending() {
    let (k, mut u, mut mail, runner) = running(Rust);
    let surface = at("one");
    let revision = post(&mut u, &surface);
    assert!(k.close_line(&u.id, surface, revision, Closed::Expired));
    u.hear(mail.try_recv().unwrap()).await;
    assert_eq!(u.queue.len(), 1);
    let (done, rested) = oneshot::channel();
    u.hear(Msg::Rest { patience: None, done }).await;
    u.tick().await;
    u.pump();
    assert!(matches!(&lock(&runner.0)[..], [Inbound::Stop { .. }]));
    u.stopped_with(raw(&())).await;
    assert!(rested.await.unwrap().is_none());
    assert!(matches!(u.phase, Phase::Resting) && mail.is_empty() && u.queue.is_empty());
}

#[tokio::test]
async fn a_new_run_with_the_same_number_cannot_claim_an_old_publication() {
    let (k, mut u, mail, runner) = running(Node);
    let surface = at("one");
    let revision = post(&mut u, &surface);
    let new = Run::new(u.package.clone().unwrap(), &u.status, u.run);
    let old = lock(&k.0.launched).insert(u.id.clone(), Arc::new(new)).unwrap();
    assert!(!k.close_line(&u.id, surface, revision, Closed::Expired));
    assert!(k.placed(Point::Line).is_empty() && !k.0.board.holds(&u.id));
    assert!(mail.is_empty() && u.queue.is_empty() && lock(&runner.0).is_empty());
    drop(old);
}

#[tokio::test]
async fn the_unbound_close_path_still_handles_other_reasons_and_points() {
    let (k, mut u, mut mail, runner) = running(Rust);
    let surface = at("one");
    let banner = Surface::new(Point::Banner, "progress");
    let revision = post(&mut u, &surface);
    k.closed(&u.id, surface.clone(), Closed::Expired);
    k.closed(&u.id, banner.clone(), Closed::Expired);
    k.closed(&u.id, surface.clone(), Closed::Dismissed);
    assert!(k.close_line(&u.id, surface.clone(), revision, Closed::Expired));
    while let Ok(message) = mail.try_recv() {
        u.hear(message).await;
    }
    u.pump();
    assert!(matches!(&lock(&runner.0)[..], [
        Inbound::Closed { surface: first, why: Closed::Expired },
        Inbound::Closed { surface: second, why: Closed::Dismissed },
        last,
    ] if first == &banner && second == &surface && expired(last, &surface)));
}

#[tokio::test]
async fn end_of_run_and_codeless_accept_each_drop_only_the_pending_expiry() {
    for accept in [false, true] {
        let (k, mut u, mut mail, first) = running(Node);
        let surface = at("one");
        let revision = post(&mut u, &surface);
        assert!(k.close_line(&u.id, surface, revision, Closed::Expired));
        u.hear(mail.try_recv().unwrap()).await;
        assert_eq!(u.queue.len(), 1);
        if accept {
            let mut next = u.package.as_deref().unwrap().clone();
            next.code = None;
            u.package = Some(Arc::new(next));
            u.held = Some(Default::default());
            u.copy = None;
            u.phase = Phase::Resting;
            u.say(&Inbound::Cancel { id: 8 });
            u.accept();
            assert!(matches!(u.phase, Phase::Idle) && !u.wants_to_run());
            assert_eq!(u.queue.len(), 1);
        } else {
            u.end_run(false).await;
            assert!(u.queue.is_empty());
        }
        assert!(lock(&first.0).is_empty());
    }
}

#[tokio::test]
async fn a_full_batch_keeps_the_expiry_bound_until_the_next_turn() {
    for by_bytes in [false, true] {
        for replace in [false, true] {
            let (k, mut u, mut mail, first) = running(if by_bytes { Node } else { Rust });
            let surface = if by_bytes {
                at(&"x".repeat(fuyu_api::Parts::BODY_LIMIT))
            } else {
                at("one")
            };
            let revision = post(&mut u, &surface);
            assert!(k.close_line(&u.id, surface.clone(), revision, Closed::Expired));
            u.hear(mail.try_recv().unwrap()).await;
            assert_eq!(u.queue.len(), 1);
            if by_bytes {
                u.say_first(&Inbound::Drive { name: "y".repeat(8192), value: 0.0, final_value: true });
            } else {
                for id in 0..256 {
                    u.say_first(&Inbound::Cancel { id });
                }
            }
            u.pump();
            let batch = std::mem::take(&mut *lock(&first.0));
            assert_eq!(batch.len(), if by_bytes { 1 } else { 256 });
            assert!(batch.iter().all(|m| matches!(m, Inbound::Drive { .. } | Inbound::Cancel { .. })));
            assert_eq!(u.queue.len(), 1);
            u.heard(b"[]", true).await;
            let next = if replace {
                let old = Arc::downgrade(u.package.as_ref().unwrap());
                let new = Arc::new(u.package.as_deref().unwrap().clone());
                lock(&k.0.book).packages.insert(u.id.clone(), new.clone());
                u.package = Some(new);
                let second = start(&mut u);
                assert!(old.upgrade().is_none());
                second
            } else {
                first.clone()
            };
            u.say(&Inbound::Cancel { id: 999 });
            u.pump();
            if replace {
                assert!(lock(&first.0).is_empty());
            }
            let mut batch = std::mem::take(&mut *lock(&next.0));
            if by_bytes && !replace {
                assert_eq!(batch.len(), 1);
                assert_eq!(u.queue.len(), 1);
                u.heard(b"[]", true).await;
                u.pump();
                batch.append(&mut lock(&next.0));
            }
            assert!(matches!(batch.last(), Some(Inbound::Cancel { id: 999 })));
            assert_eq!(batch.len(), if replace { 1 } else { 2 });
            if !replace {
                assert!(expired(&batch[0], &surface));
            }
            assert!(u.queue.is_empty() && mail.is_empty() && u.next == 0);
        }
    }
}
