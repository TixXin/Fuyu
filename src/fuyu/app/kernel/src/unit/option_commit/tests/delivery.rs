use fuyu_api::{Closed, Outbound, Point, Surface, raw, view::{Line, Span}};
use tokio::{sync::oneshot, time::Instant};

use super::*;
use crate::{SettingsError, cause::Cause, copy::Run, unit::{Ask, Question}};

#[derive(Clone, Copy)]
enum Write {
    Set,
    Adopt,
    Patch,
    Own,
}

struct ChangeOnReceipt(Arc<Author>, Arc<Kernel>);

impl Running for ChangeOnReceipt {
    fn stop(&self) {}

    fn turn(&self, count: u32, batch: Vec<u8>) {
        self.0.turn(count, batch);
        let handle = self.1.0.book.try_lock().unwrap().units[ID].clone();
        assert!(handle.gate.options.0.try_write().is_ok());
        self.1.set(ID, "screen", Some(json!("right"))).unwrap();
    }
}

#[tokio::test]
async fn changing_settings_inside_the_runner_cannot_unsend_the_call_or_deadlock() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let mut rig = Rig::new(&world, ID, runtime);
        rig.unit.copy = Some(Arc::new(ChangeOnReceipt(rig.author.clone(), rig.kernel.clone())));
        let old = rig.send(Direct, layout("left"));
        rig.step().await;
        rig.batch(vec![Call(1, layout("left"))]);
        rig.unit.copy = Some(rig.author.clone());
        rig.step().await;
        failed(old, Failure::CANCELLED);
        rig.answer(vec![done(1, "layout", "late")]).await;
        rig.batch(vec![Cancel(1), Settings(json!("right"))]);
        rig.answer(vec![]).await;
        rig.quiet();
    }
}

#[tokio::test]
async fn a_valid_reply_allows_one_write_only_with_the_original_snapshot() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let mut rig = Rig::new(&world, ID, runtime);
        let before = rig.kernel.settings_snapshot(ID).await.unwrap();
        let request = rig.send(Direct, layout("left"));
        rig.step().await;
        rig.batch(vec![Call(1, layout("left"))]);
        rig.answer(vec![done(1, "layout", "wide")]).await;
        let answer = ready(request).unwrap();
        let patch = || rig.kernel.patch_settings(
            ID, &before, [(answer.key.clone(), answer.items[0].clone())].into(), Default::default(),
        );
        assert_eq!(patch().await.unwrap().values()["layout"], "wide");
        assert_eq!(patch().await.unwrap_err(), SettingsError::Conflict);
        assert_eq!(rig.mail.len(), 1);
        rig.step().await;
        rig.batch(vec![Settings(json!("left"))]);
        rig.answer(vec![]).await;
        rig.quiet();
    }
}

async fn change(rig: &Rig, write: Write) {
    let kernel = &rig.kernel;
    let values = [("screen".into(), json!("right"))].into();
    match write {
        Write::Set => kernel.set(ID, "screen", Some(json!("right"))).unwrap(),
        Write::Adopt => assert!(kernel.adopt(ID, "screen", json!("right")).unwrap()),
        Write::Patch => {
            let snapshot = kernel.settings_snapshot(ID).await.unwrap();
            kernel.patch_settings(ID, &snapshot, values, Default::default()).await.unwrap();
        }
        Write::Own => {
            kernel.patch_own_settings(ID, rig.unit.settings.clone(), values, Default::default()).await.unwrap();
        }
    }
    assert_eq!(kernel.settings(ID).unwrap()["screen"], "right");
    assert_eq!(rig.unit.settings["screen"], "left");
}

#[tokio::test]
async fn a_committed_change_wins_even_when_the_request_is_first_in_the_mailbox() {
    for runtime in [Rust, Node] {
        for write in [Write::Set, Write::Adopt, Write::Patch, Write::Own] {
            let world = World::new();
            let mut rig = Rig::new(&world, ID, runtime);
            let old = rig.send(Direct, layout("left"));
            change(&rig, write).await;
            assert_eq!(rig.mail.len(), 2);
            rig.step().await;
            failed(old, Failure::CANCELLED);
            assert_eq!(rig.unit.settings["screen"], "left");
            assert!(rig.unit.calm() && lock(&rig.author.batches).is_empty());
            rig.step().await;
            rig.batch(vec![Settings(json!("right"))]);
            rig.answer(vec![]).await;
            rig.success("right", 1).await;
            assert_eq!(rig.kernel.settings(ID).unwrap()["layout"], "auto");
        }
    }
}

#[tokio::test]
async fn completion_ahead_of_settings_does_not_release_a_stale_queued_query() {
    for runtime in [Rust, Node] {
        for write in [Write::Set, Write::Adopt, Write::Patch, Write::Own] {
            let world = World::new();
            let mut rig = Rig::new(&world, ID, runtime);
            rig.previous();
            let old = rig.send(Loader, layout("left"));
            rig.step().await;
            assert_eq!(rig.unit.queue.len(), 1);
            rig.release(vec![]);
            change(&rig, write).await;
            assert_eq!(rig.mail.len(), 2);
            rig.step().await;
            failed(old, Failure::CANCELLED);
            assert!(rig.unit.calm() && lock(&rig.author.batches).is_empty());
            assert_eq!(rig.unit.settings["screen"], "left");
            rig.step().await;
            rig.batch(vec![Settings(json!("right"))]);
            rig.answer(vec![]).await;
            rig.success("right", 2).await;
        }
    }
}

#[tokio::test]
async fn a_sent_query_is_cancelled_once_or_its_earlier_reply_is_refused_on_read() {
    for runtime in [Rust, Node] {
        for reply_first in [false, true] {
            let world = World::new();
            let mut rig = Rig::new(&world, ID, runtime);
            let before = rig.kernel.settings_snapshot(ID).await.unwrap();
            let old = rig.send(Direct, layout("left"));
            rig.step().await;
            rig.batch(vec![Call(1, layout("left"))]);
            if reply_first {
                rig.release(vec![done(1, "layout", "late")]);
            }
            change(&rig, Write::Patch).await;
            rig.step().await;
            failed(old, Failure::CANCELLED);
            if reply_first {
                rig.step().await;
                rig.batch(vec![Settings(json!("right"))]);
            } else {
                rig.answer(vec![done(1, "layout", "late")]).await;
                rig.batch(vec![Cancel(1), Settings(json!("right"))]);
            }
            rig.answer(vec![]).await;
            let values = [("layout".into(), json!("late"))].into();
            let conflict = rig.kernel.patch_settings(ID, &before, values, Default::default()).await;
            assert_eq!(conflict.unwrap_err(), SettingsError::Conflict);
            assert_eq!(rig.kernel.settings(ID).unwrap()["layout"], "auto");
            rig.success("right", 2).await;
        }
    }
}

#[tokio::test]
async fn a_stale_direct_retry_cannot_replace_valid_searches_or_another_plugin() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let mut rig = Rig::new(&world, ID, runtime);
        let mut other = Rig::new(&world, OTHER, runtime);
        let independent = other.send(Direct, layout("left"));
        change(&rig, Write::Set).await;
        rig.step().await;
        rig.batch(vec![Settings(json!("right"))]);
        let red = query("layout", "right", "red");
        let blue = query("layout", "right", "blue");
        let a = rig.send(Loader, red.clone());
        let b = rig.send(Loader, blue.clone());
        let direct = rig.send(Direct, layout("right"));
        for _ in 0..3 { rig.step().await; }
        failed(rig.request(Direct, layout("left")), Failure::CANCELLED);
        rig.answer(vec![]).await;
        rig.batch(vec![Call(1, red), Call(2, blue), Call(3, layout("right"))]);
        failed(rig.kernel.settings_options(ID, layout("left")), Failure::CANCELLED);
        other.step().await;
        other.batch(vec![Call(1, layout("left"))]);
        rig.answer(vec![done(3, "layout", "one"), done(1, "layout", "two"), done(2, "layout", "three")]).await;
        other.answer(vec![done(1, "layout", "four")]).await;
        for (request, item) in [(direct, "one"), (a, "two"), (b, "three"), (independent, "four")] {
            assert_eq!(ready(request).unwrap().items, [json!(item)]);
        }
        rig.quiet();
        other.quiet();
    }
}

#[tokio::test]
async fn filtering_one_slot_preserves_line_expiry_drives_commands_and_other_options() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let mut rig = Rig::new(&world, ID, runtime);
        rig.previous();
        let run = Run::new(rig.package(), &rig.unit.status, rig.unit.run);
        lock(&rig.kernel.0.launched).insert(ID.into(), Arc::new(run));
        let surface = Surface::new(Point::Line, "progress");
        let content = raw(&Line::new().with_spans(vec![Span::new("八秒")]).with_ttl_ms(8000)).unwrap();
        rig.unit.obey(Outbound::Put { surface: surface.clone(), content });
        let revision = rig.kernel.placed(Point::Line)[0].revision;
        assert!(rig.kernel.close_line(ID, surface, revision, Closed::Expired));
        let stale = rig.send(Direct, layout("left"));
        let (reply, response) = oneshot::channel();
        rig.unit.tx.send(Msg::Ask(Ask {
            ticket: 500, reply, since: Instant::now(),
            question: Question::Command {
                command: "check".into(), input: None, cause: Cause::default(), intent: None,
            },
        })).unwrap();
        let style = query("style", "dark", "fine");
        let valid = rig.send(Loader, style.clone());
        for _ in 0..4 { rig.step().await; }
        rig.unit.say(&Inbound::Drive { name: "x".into(), value: 0., final_value: true });
        rig.release(vec![]);
        change(&rig, Write::Own).await;
        rig.step().await;
        failed(stale, Failure::CANCELLED);
        rig.batch(vec![Expired, Command(2), Call(3, style), Drive]);
        assert_eq!(rig.unit.waiting.len(), 2);
        rig.step().await;
        rig.answer(vec![done(3, "style", "plain"), json!({"done":{"id":2,"body":42}}), done(1, "layout", "late")]).await;
        assert_eq!(ready(valid).unwrap().items, [json!("plain")]);
        assert_eq!(response.await.unwrap().unwrap(), b"42");
        rig.batch(vec![Settings(json!("right"))]);
        rig.answer(vec![]).await;
        rig.quiet();
    }
}
