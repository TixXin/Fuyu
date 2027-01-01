use std::task::{Context, Waker};

use fuyu_api::{Caller, Command, view::Banner};
use serde_json::json;

use super::*;
use crate::unit::pump::tests::setup_with_capacity;

fn check(k: &Kernel, u: &Unit, rows: &[(&Surface, u64)]) {
    let placed = k.placed(Point::Line);
    assert_eq!(placed.len(), rows.len());
    for &(surface, revision) in rows {
        let row = placed.iter().find(|row| row.surface == *surface).unwrap();
        assert_eq!((&row.plugin, row.revision), (&u.id, revision));
        let line: Line = serde_json::from_str(row.content.get()).unwrap();
        assert_eq!(line, Line::new().with_spans(vec![Span::new("八秒")]).with_ttl_ms(8000));
    }
    assert_eq!(k.0.board.holds(&u.id), !rows.is_empty());
}

fn try_third(u: &mut Unit, surface: &Surface) {
    let line = Line::new().with_spans(vec![Span::new("第三条")]).with_ttl_ms(8000);
    u.obey(Outbound::Put { surface: surface.clone(), content: raw(&line).unwrap() });
}

#[tokio::test]
async fn a_different_key_fits_before_the_first_envelope_is_even_read() {
    for runtime in [Rust, Node] {
        let (k, mut u, mut mail, runner) = running(runtime);
        let a = at("first");
        let b = Surface::new(Point::Line, "count");
        let next = at("second");
        let old = post(&mut u, &a);
        let other = post(&mut u, &b);
        try_third(&mut u, &next);
        check(&k, &u, &[(&a, old), (&b, other)]);
        assert!(k.close_line(&u.id, a.clone(), old, Closed::Expired));
        check(&k, &u, &[(&b, other)]);
        let fresh = post(&mut u, &next);
        assert!(!k.close_line(&u.id, next.clone(), old, Closed::Expired));
        assert!(!k.close_line(&u.id, a.clone(), old, Closed::Expired));
        try_third(&mut u, &a);
        check(&k, &u, &[(&next, fresh), (&b, other)]);
        assert_eq!(mail.len(), 1);
        assert!(u.queue.is_empty() && lock(&runner.0).is_empty());
        u.hear(mail.try_recv().unwrap()).await;
        assert_eq!(u.queue.len(), 1);
        assert!(lock(&runner.0).is_empty());
        u.pump();
        assert!(matches!(&lock(&runner.0)[..], [one] if expired(one, &a)));
        check(&k, &u, &[(&next, fresh), (&b, other)]);
        u.heard(b"[]", true).await;
        assert!(u.calm() && mail.is_empty());
    }
}

#[tokio::test]
async fn a_late_envelope_cannot_spend_the_same_text_reposted_and_expired_again() {
    for runtime in [Rust, Node] {
        let (k, mut u, mut mail, runner) = running(runtime);
        let a = at("one");
        let b = at("two");
        let old = post(&mut u, &a);
        let second = post(&mut u, &a);
        assert!(second > old);
        assert!(!k.close_line(&u.id, a.clone(), old, Closed::Expired));
        check(&k, &u, &[(&a, second)]);
        assert!(k.close_line(&u.id, a.clone(), second, Closed::Expired));
        let other = post(&mut u, &b);
        let fresh = post(&mut u, &a);
        assert!(fresh > second);
        assert!(k.close_line(&u.id, b.clone(), other, Closed::Expired));
        assert!(k.close_line(&u.id, a.clone(), fresh, Closed::Expired));
        check(&k, &u, &[]);
        assert_eq!(mail.len(), 3);
        u.hear(mail.try_recv().unwrap()).await;
        assert!(u.queue.is_empty());
        u.hear(mail.try_recv().unwrap()).await;
        u.say(&Inbound::Cancel { id: 9 });
        u.hear(mail.try_recv().unwrap()).await;
        assert!(!u.wants_to_run() && lock(&runner.0).is_empty());
        u.pump();
        assert!(matches!(&lock(&runner.0)[..],
            [first, Inbound::Cancel { id: 9 }, last] if expired(first, &b) && expired(last, &a)
        ));
        assert_eq!((u.next, u.user_at, u.unopened), (0, None, true));
    }
}

#[tokio::test]
async fn a_full_batch_keeps_the_other_close_when_one_is_reposted_or_withdrawn() {
    for repost in [true, false] {
        let (k, mut u, mut mail, runner) = running(Node);
        let (a, b) = (at("one"), at("two"));
        let old = post(&mut u, &a);
        let other = post(&mut u, &b);
        for id in 0..256 {
            u.say(&Inbound::Cancel { id });
        }
        assert!(k.close_line(&u.id, a.clone(), old, Closed::Expired));
        assert!(k.close_line(&u.id, b.clone(), other, Closed::Expired));
        u.hear(mail.try_recv().unwrap()).await;
        u.say(&Inbound::Cancel { id: 300 });
        u.hear(mail.try_recv().unwrap()).await;
        u.pump();
        let full = std::mem::take(&mut *lock(&runner.0));
        assert_eq!(full.len(), 256);
        assert!(full.iter().all(|message| matches!(message, Inbound::Cancel { .. })));
        assert_eq!(u.queue.len(), 3);
        check(&k, &u, &[]);
        u.heard(b"[]", true).await;
        if repost {
            let fresh = post(&mut u, &a);
            assert!(fresh > old);
            check(&k, &u, &[(&a, fresh)]);
        } else {
            u.obey(Outbound::Remove { surface: a });
            check(&k, &u, &[]);
        }
        u.say(&Inbound::Cancel { id: 301 });
        u.pump();
        assert!(matches!(&lock(&runner.0)[..],
            [Inbound::Cancel { id: 300 }, close, Inbound::Cancel { id: 301 }] if expired(close, &b)
        ));
        assert!(u.queue.is_empty() && mail.is_empty());
    }
}

#[tokio::test]
async fn withdrawal_after_encoding_keeps_the_neighbour_and_command_in_order() {
    for runtime in [Rust, Node] {
        let (k, mut u, mut mail) = setup_with_capacity(runtime, 4);
        let mut package = u.package.as_deref().unwrap().clone();
        let mut command = Command::new("receive".into(), Default::default());
        command.accepts.push("text".into());
        Arc::make_mut(&mut package.manifest).commands.push(command);
        let package = Arc::new(package);
        lock(&k.0.book).packages.insert(u.id.clone(), package.clone());
        u.package = Some(package.clone());
        let runner = start(&mut u);
        let (a, b) = (at("one"), at("two"));
        for surface in [&a, &b] {
            let revision = post(&mut u, surface);
            assert!(k.close_line(&u.id, surface.clone(), revision, Closed::Expired));
            u.hear(mail.try_recv().unwrap()).await;
        }
        let shared = u.shared.clone();
        let id = u.id.clone();
        let mut transfer = Box::pin(k.dispatch(
            (&id, Arc::downgrade(&package)), "receive", "text", json!({"text":"sample"}),
            (Caller::new(), None), move || {
                assert!(shared.board.remove(&package.id, &a).is_none());
                Ok(())
            },
        ));
        assert!(transfer.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
        u.hear(mail.try_recv().unwrap()).await;
        assert_eq!(u.queue.len(), 3);
        u.pump();
        assert!(matches!(&lock(&runner.0)[..],
            [close, Inbound::Command { id: 1, command, .. }] if expired(close, &b) && command == "receive"
        ));
        u.heard(br#"[{"done":{"id":1,"body":null}}]"#, true).await;
        transfer.await.unwrap();
        assert!(u.calm() && mail.is_empty());
    }
}

#[tokio::test]
async fn removal_needs_no_receiver_and_never_spends_a_banner_or_a_neighbours_slot() {
    for runtime in [Rust, Node] {
        let (k, mut u, mail, runner) = running(runtime);
        let a = Surface::new(Point::Line, "progress");
        let banner = Surface::new(Point::Banner, &a.id);
        let other: Arc<str> = "@sample/other".into();
        let revision = post(&mut u, &a);
        u.obey(Outbound::Put { surface: banner.clone(), content: raw(&Banner::new()).unwrap() });
        let card = k.banner_revision(&u.id, &a.id).unwrap();
        k.0.board.put(&other, &a, raw(&Line::new()).unwrap().into(), u.run, false).unwrap();
        let neighbour = k.placed(Point::Line).into_iter().find(|row| row.plugin == other).unwrap();
        drop(mail);
        assert!(!k.close_line(&other, a.clone(), revision, Closed::Expired));
        assert!(!k.close_line(&u.id, a.clone(), revision, Closed::Expired));
        let rows = k.placed(Point::Line);
        assert_eq!(rows.len(), 1);
        assert_eq!((&rows[0].plugin, rows[0].revision), (&other, neighbour.revision));
        assert_eq!(k.banner_revision(&u.id, &a.id), Some(card));
        assert!(k.0.board.holds(&u.id));
        assert!(!k.close_line(&other, a, neighbour.revision, Closed::Expired));
        assert!(k.placed(Point::Line).is_empty() && !k.0.board.holds(&other));
        assert_eq!(k.0.board.remove(&u.id, &banner), Some((card, false)));
        assert!(!k.0.board.holds(&u.id) && lock(&runner.0).is_empty());
    }
}

#[tokio::test]
async fn ending_a_run_invalidates_its_unread_mail_even_if_the_next_run_reuses_its_number() {
    for runtime in [Rust, Node] {
        let (k, mut u, mut mail, first) = running(runtime);
        let a = at("one");
        let number = u.run;
        let previous = Arc::downgrade(&lock(&k.0.launched)[&u.id]);
        let old = post(&mut u, &a);
        assert!(k.close_line(&u.id, a.clone(), old, Closed::Expired));
        let delayed = mail.try_recv().unwrap();
        u.end_run(false).await;
        assert!(previous.upgrade().is_none());
        u.run = number - 1;
        let second = start(&mut u);
        assert_eq!(u.run, number);
        let fresh = post(&mut u, &a);
        assert!(k.close_line(&u.id, a.clone(), fresh, Closed::Expired));
        u.hear(mail.try_recv().unwrap()).await;
        u.hear(delayed).await;
        assert_eq!(u.queue.len(), 1);
        u.pump();
        assert!(lock(&first.0).is_empty());
        assert!(matches!(&lock(&second.0)[..], [message] if expired(message, &a)));
        assert!(mail.is_empty() && u.queue.is_empty());
    }
}
