use std::cell::Cell;

use app_kernel::{News, Status};
use app_render::{Event, Page};
use app_shell_core::arbiter::banner::Closed as CardClosed;
use fuyu_view::{Amount, Banner, Level, button, progress, text};
use gpui::Entity;

use super::*;
use crate::plugins::recovery::{Problem, Recorder, Recording};

#[path = "waiting_rows/fixture.rs"]
mod fixture;

use fixture::{Body, GRID, LIST, Queue, review, review_starting_with, tail};

fn cards(plugin: &str) -> [At; 2] {
    ["first", "second"].map(|id| At::new(plugin, Point::Banner, id))
}

fn body(page: &Entity<Page>, cx: &TestAppContext) -> Body {
    cx.read(|cx| Body::of(page, cx))
}

fn changed(before: &Body, after: &Body, key: &str) {
    assert_eq!(before.source, after.source);
    assert_eq!(before.ends.len(), 2);
    assert_eq!(after.ends.len(), 2);
    let other = if key == LIST { GRID } else { LIST };
    assert_eq!(before.end(other), after.end(other));
    let (old, new) = (before.end(key), after.end(key));
    assert!(old.last_loaded);
    assert!(!new.last_loaded);
    assert_eq!(old.generation.entity, new.generation.entity);
    assert_ne!(old.generation, new.generation);
}

fn contains(page: &Entity<Page>, key: &str, version: usize, cx: &TestAppContext) -> bool {
    let marker = format!("{key}-{}-v{version}", tail(key).end - 1);
    cx.read(|cx| page.read(cx).input(&marker).is_some())
}

fn writes(page: &Entity<Page>, cx: &mut TestAppContext) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let seen = count.clone();
    cx.update(|cx| cx.observe(page, move |_, _| seen.set(seen.get() + 1)).detach());
    count
}

#[gpui::test]
fn a_queued_change_reaches_the_first_frame_without_fetching_behind_the_front_card(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        for key in [LIST, GRID] {
            let q = Queue::new(cx, plugin);
            let [first, second] = cards(plugin);
            let bridge = &q.rig.bridge;
            let front = q.post(&first, cx);
            q.change(&second, json!(review_starting_with("乙", key)), cx);
            let page = bridge.element(&second).unwrap();
            assert!(bridge.active(&first) && !bridge.active(&second));
            let untouched = body(&front, cx);
            let original = body(&page, cx);
            let revision = bridge.drawn_revision(&second).unwrap();
            let old_need = q.need(&second, key, cx);
            let launches = q.rig.world.fakes.launches.load(Ordering::SeqCst);
            q.change(&second, json!(key), cx);
            let stale = body(&page, cx);
            changed(&original, &stale, key);
            q.change(&second, json!(key), cx);
            q.change(&second, json!(1), cx);
            for i in 0..256 {
                let list = format!("missing-{i}");
                q.send(q.receive(News::Changed {
                    plugin: plugin.into(), surface: second.surface.clone(), list: Some(list.clone()),
                }), cx);
                let refresh = bridge.refresh.borrow();
                assert_eq!(refresh.version(&second, &list), refresh.version(&second, "unknown"));
            }
            q.send(q.need(&second, key, cx), cx);
            cx.run_until_parked();
            assert_eq!(q.rig.world.fakes.launches.load(Ordering::SeqCst), launches);
            q.calls(&second, &[]);
            assert_eq!(body(&front, cx), untouched);
            assert_eq!(body(&page, cx), stale);
            assert_eq!(bridge.drawn_revision(&second), Some(revision));
            assert!(!bridge.read.borrow().contains(&second));

            q.front(&second, cx);
            let first_frame = q.first_frame(&second, cx);
            assert_eq!(first_frame, stale);
            assert_eq!(bridge.element(&second).unwrap().entity_id(), page.entity_id());
            let head = q.mail().into_iter().find(|msg| matches!(msg, Msg::Told {
                at, source, event: Event::Rows { list, from, to }, version,
            } if *at == second && *source == page.entity_id() && list == key && (*from, *to) == (0, 40)
                && Some(*version) == bridge.refresh.borrow().row_version(&second, *source, list)))
                .expect("首帧缺少当前清单的补行请求");
            q.send(old_need, cx);
            cx.run_until_parked();
            q.calls(&second, &[]);
            let head = q.answer(&second, head, false, cx);
            let count = writes(&page, cx);
            q.send(head, cx);
            assert_eq!(count.get(), 1);
            assert!(cx.read(|cx| page.read(cx).input(&format!("{key}-39-v2")).is_some()));
            assert_eq!(body(&page, cx), stale);
            let current = q.reply(&second, key, false, cx);
            q.send(current, cx);
            assert_eq!(count.get(), 2);
            assert!(contains(&page, key, 2, cx));
            let loaded = body(&page, cx);
            assert!(loaded.end(key).last_loaded);
            assert_eq!(loaded.end(key).generation, stale.end(key).generation);
            cx.update(|cx| page.update(cx, |_, cx| {
                bridge.banner_seen(Some((plugin, "second")), cx);
                bridge.banner_seen(Some((plugin, "second")), cx);
            }));
            q.front(&first, cx);
            q.front(&second, cx);
            assert_eq!(body(&page, cx), loaded);
            assert_eq!(body(&front, cx), untouched);
            q.ranges(&second, &[(key, 0..40), (key, tail(key))]);
            q.rig.finish(cx);
        }
    }
}

#[gpui::test]
fn withdrawing_the_front_card_promotes_the_new_list_and_keeps_the_grid_reply(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        let q = Queue::new(cx, plugin);
        let [first, second] = cards(plugin);
        let page = q.pair(&first, &second, cx);
        q.front(&second, cx);
        let grid = q.reply(&second, GRID, false, cx);
        q.front(&first, cx);
        let original = body(&page, cx);
        q.change(&second, json!(LIST), cx);
        q.change(&first, Value::Null, cx);
        assert!(q.rig.bridge.active(&second));
        let promoted = q.first_frame(&second, cx);
        changed(&original, &promoted, LIST);
        let count = writes(&page, cx);
        q.send(grid, cx);
        assert_eq!(count.get(), 1);
        assert!(contains(&page, GRID, 0, cx));
        assert_eq!(body(&page, cx).end(LIST), promoted.end(LIST));
        q.calls(&second, &[GRID]);
        q.rig.finish(cx);
    }
}

#[gpui::test]
fn old_success_and_failure_cannot_take_the_new_tail_after_each_rotation(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        for key in [LIST, GRID] {
            let q = Queue::new(cx, plugin);
            let [first, second] = cards(plugin);
            let page = q.pair(&first, &second, cx);
            q.front(&second, cx);
            for fail in [false, true] {
                let loaded = body(&page, cx);
                let old = q.reply(&second, key, fail, cx);
                q.front(&first, cx);
                q.change(&second, json!(key), cx);
                q.front(&second, cx);
                let stale = body(&page, cx);
                changed(&loaded, &stale, key);
                let pending = fail.then(|| q.reply(&second, key, false, cx));
                let count = writes(&page, cx);
                q.send(old, cx);
                assert_eq!(count.get(), 0);
                assert_eq!(body(&page, cx), stale);
                assert!(!contains(&page, key, 0, cx));
                let good = pending.unwrap_or_else(|| q.reply(&second, key, false, cx));
                q.send(good, cx);
                assert_eq!(count.get(), 1);
                assert!(contains(&page, key, if fail { 2 } else { 1 }, cx));
                assert!(body(&page, cx).end(key).last_loaded);
            }
            q.calls(&second, &[key, key, key, key]);
            q.rig.finish(cx);
        }
    }
}

#[gpui::test]
fn no_change_can_move_from_the_old_page_or_the_decode_gap_to_a_repost(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        let q = Queue::new(cx, plugin);
        let [first, second] = cards(plugin);
        let old = q.pair(&first, &second, cx);
        let original = body(&old, cx);
        let closed = q.card(&second, cx);
        let before = q.message(&second, json!(LIST));
        let stale = q.message(&second, json!(GRID));
        let withdrawn = q.message(&second, Value::Null);
        let repost = q.message(&second, json!(review("second")));
        q.send(before, cx);
        assert_eq!(body(&old, cx), original);
        let between = q.message(&second, json!(GRID));
        let delayed = q.message(&second, json!(LIST));
        let bridge = &q.rig.bridge;
        q.rig.island.update(cx, |island, window, cx| {
            bridge.take(repost, island, window, cx);
            assert!(bridge.pending_banners.borrow().contains_key(&second));
            assert_eq!(bridge.element(&second).unwrap().entity_id(), old.entity_id());
            bridge.take(between, island, window, cx);
            assert_eq!(Body::of(&old, cx), original);
        }).unwrap();
        cx.run_until_parked();
        let new = bridge.element(&second).unwrap();
        let fresh = body(&new, cx);
        assert_ne!(fresh.source, original.source);
        assert_ne!(bridge.drawn_revision(&second), Some(closed.revision()));
        q.send(stale, cx);
        q.send(delayed, cx);
        q.send(withdrawn, cx);
        q.send(Msg::News(News::Changed {
            plugin: plugin.into(), surface: second.surface.clone(), list: Some(GRID.into()),
        }), cx);
        cx.update(|cx| bridge.request_closed(&closed, CardClosed::Dismissed, cx));
        assert_eq!(body(&new, cx), fresh);
        assert_eq!(body(&old, cx), original);
        q.change(&second, json!(LIST), cx);
        q.front(&second, cx);
        changed(&fresh, &body(&new, cx), LIST);
        q.calls(&second, &[]);
        q.rig.finish(cx);
    }
}

#[gpui::test]
fn a_new_install_never_updates_an_inherited_card_or_replays_its_old_changes(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        for node in [false, true] {
            let q = Queue::new(cx, plugin);
            let [first, second] = cards(plugin);
            let old = q.pair(&first, &second, cx);
            let bridge = &q.rig.bridge;
            let revision = bridge.drawn_revision(&second).unwrap();
            q.front(&second, cx);
            let old_rows = q.reply(&second, GRID, false, cx);
            q.front(&first, cx);
            let late = q.message(&second, json!(GRID));
            q.change(&second, json!(LIST), cx);
            let before = body(&old, cx);
            q.reinstall(plugin, node);
            assert_eq!(q.rig.world.kernel.banner_revision(plugin, "second"), Some(revision));
            q.send(q.receive(News::Plugins), cx);
            assert!(bridge.drawn.borrow().values().all(|card| card.rows.is_none()));
            q.send(late, cx);
            q.change(&second, json!(GRID), cx);
            q.front(&second, cx);
            q.send(q.need(&second, GRID, cx), cx);
            cx.run_until_parked();
            q.calls(&second, &[GRID]);
            assert_eq!(body(&old, cx), before);
            let fresh = q.post(&second, cx);
            assert_ne!(bridge.drawn_revision(&second), Some(revision));
            assert_ne!(fresh.entity_id(), old.entity_id());
            let loaded = body(&fresh, cx);
            assert!(loaded.ends.iter().all(|end| end.last_loaded));
            q.change(&second, json!(GRID), cx);
            changed(&loaded, &body(&fresh, cx), GRID);
            let rows = q.reply(&second, GRID, false, cx);
            let count = writes(&fresh, cx);
            q.send(old_rows, cx);
            assert_eq!(count.get(), 0);
            assert!(!body(&fresh, cx).end(GRID).last_loaded);
            q.send(rows, cx);
            assert_eq!(count.get(), 1);
            assert!(contains(&fresh, GRID, 2, cx));
            assert!(body(&fresh, cx).end(GRID).last_loaded);
            q.calls(&second, &[GRID, GRID]);
            q.rig.finish(cx);
        }
    }
}

#[gpui::test]
fn a_queued_close_or_withdrawal_releases_the_page_and_late_row_work(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        for dismissed in [false, true] {
            let q = Queue::new(cx, plugin);
            let [first, second] = cards(plugin);
            let page = q.pair(&first, &second, cx);
            q.front(&second, cx);
            let reply = q.reply(&second, LIST, false, cx);
            q.front(&first, cx);
            q.change(&second, json!(GRID), cx);
            let late = q.message(&second, json!(LIST));
            let bridge = &q.rig.bridge;
            let original = body(&page, cx);
            let card = q.card(&second, cx);
            if dismissed {
                cx.update(|cx| bridge.request_closed(&card, CardClosed::Dismissed, cx));
            } else {
                q.change(&second, Value::Null, cx);
            }
            q.send(late, cx);
            q.send(reply, cx);
            assert_eq!(body(&page, cx), original);
            assert!(bridge.active(&first));
            assert!(bridge.element(&second).is_none());
            assert!(bridge.drawn_revision(&second).is_none());
            assert!(!bridge.refresh.borrow().has_installed_tree(&second));
            assert!(q.rig.world.kernel.banner_revision(plugin, "second").is_none());
            q.calls(&second, &[LIST]);
            q.rig.finish(cx);
        }
    }
}

#[gpui::test]
fn replacing_a_waiting_body_with_a_placeholder_text_no_body_or_refusal_cannot_seed_the_next_one(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        let invalid = review("坏正文").with_content(Some(Box::new(button("").into())));
        let plain = review("纯文本").with_content(Some(Box::new(text("请核对").into())));
        let bare = review("没有正文").with_content(None);
        let refused = review("不显示").with_level(Level::Ambient);
        for (replacement, present, failed) in [
            (invalid, true, true), (plain, true, false), (bare, false, false), (refused, false, false),
        ] {
            let q = Queue::new(cx, plugin);
            let [first, second] = cards(plugin);
            let page = q.pair(&first, &second, cx);
            let bridge = &q.rig.bridge;
            q.change(&second, json!(GRID), cx);
            let stale = body(&page, cx);
            let delayed = q.message(&second, json!(LIST));
            q.change(&second, json!(replacement), cx);
            assert_eq!(bridge.failed.borrow().contains(&second), failed);
            assert_eq!(bridge.element(&second).is_some(), present);
            if let Some(visible) = bridge.element(&second) {
                assert!(body(&visible, cx).ends.is_empty());
            }
            assert!(bridge.drawn.borrow().get(&second).is_none_or(|card| card.rows.is_none()));
            if !present || failed {
                assert!(!bridge.refresh.borrow().has_installed_tree(&second));
            }
            q.change(&second, json!(LIST), cx);
            let new = q.post(&second, cx);
            q.send(delayed, cx);
            q.front(&second, cx);
            assert_ne!(new.entity_id(), page.entity_id());
            assert_eq!(body(&page, cx), stale);
            assert!(body(&new, cx).ends.iter().all(|end| end.last_loaded));
            q.calls(&second, &[]);
            q.rig.finish(cx);
        }
    }
}

#[gpui::test]
fn ordinary_progress_needs_no_scrolling_and_progress_alone_never_resets_a_list(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        let q = Queue::new(cx, plugin);
        let [first, second] = cards(plugin);
        let bridge = &q.rig.bridge;
        let progress = progress("进度", Amount::Live("step".into()));
        let ordinary = Banner::new().with_title("下载".into()).with_content(Some(Box::new(progress.into())));
        q.change(&first, json!(ordinary), cx);
        let short = bridge.element(&first).unwrap();
        let initial = body(&short, cx);
        assert!(initial.ends.is_empty());
        assert!(bridge.active(&first));
        q.change(&first, json!(1), cx);
        assert_eq!(body(&bridge.element(&first).unwrap(), cx), initial);
        let page = q.post(&second, cx);
        let loaded = body(&page, cx);
        assert!(loaded.end(LIST).last_loaded && loaded.end(GRID).last_loaded);
        q.change(&second, json!(2), cx);
        q.front(&second, cx);
        q.change(&second, json!(3), cx);
        assert_eq!(body(&page, cx), loaded);
        q.calls(&second, &[]);
        q.rig.finish(cx);
    }
}

#[gpui::test]
fn turning_off_before_promotion_drops_the_changed_card_and_late_messages(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        let q = Queue::new(cx, plugin);
        let [first, second] = cards(plugin);
        let page = q.pair(&first, &second, cx);
        q.change(&second, json!(GRID), cx);
        let late = q.message(&second, json!(LIST));
        let before = body(&page, cx);
        q.rig.runtime.block_on(q.rig.world.kernel.turn_off(plugin, Why::User)).unwrap();
        q.send(Msg::News(News::Status { plugin: plugin.into(), status: Status::Off { why: Some(Why::User) } }), cx);
        q.send(late, cx);
        assert_eq!(body(&page, cx), before);
        for at in [first, second] {
            assert!(q.rig.bridge.element(&at).is_none());
            assert!(q.rig.bridge.drawn_revision(&at).is_none());
            assert!(!q.rig.bridge.refresh.borrow().has_installed_tree(&at));
        }
        q.rig.finish(cx);
    }
}

struct Record;

impl Recorder for Record {
    fn check(&mut self, _: &str, _: &Surface, _: bool) -> Result<(), Problem> { Ok(()) }
    fn begin(&mut self, _: &str, _: &Surface, _: bool) -> Result<(), Problem> { Ok(()) }
    fn end(&mut self, _: &str, _: &Surface, _: bool) -> Result<(), Problem> { Ok(()) }
    fn clean(&mut self) {}
}

#[gpui::test]
async fn shutdown_prevents_a_queued_change_or_prepared_answer_from_reaching_a_page(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        let q = Queue::new(cx, plugin);
        let bridge = &q.rig.bridge;
        let (recording, drained) = cx.update(|cx| Recording::start(|| Record, cx));
        bridge.protect(recording).await;
        let [first, second] = cards(plugin);
        let page = q.pair(&first, &second, cx);
        let shown = bridge.element(&first).unwrap();
        let reply = q.reply(&first, LIST, false, cx);
        q.change(&second, json!(GRID), cx);
        let late = q.message(&second, json!(LIST));
        let before = body(&page, cx);
        bridge.stop_recording();
        drained.await;
        q.send(reply, cx);
        assert!(!contains(&shown, LIST, 0, cx));
        q.rig.island.update(cx, |island, window, cx| island.close_up(window, cx)).unwrap();
        q.send(late, cx);
        assert_eq!(body(&page, cx), before);
        assert!(bridge.drawn.borrow().values().all(|card| card.rows.is_none()));
        q.calls(&first, &[LIST]);
        q.rig.finish(cx);
    }
}

#[gpui::test]
fn delivering_a_waiting_change_to_an_idle_author_does_not_wake_it(cx: &mut TestAppContext) {
    for plugin in [RUST, NODE] {
        let q = Queue::new(cx, plugin);
        let [first, second] = cards(plugin);
        let page = q.pair(&first, &second, cx);
        let original = body(&page, cx);
        let update = q.message(&second, json!(GRID));
        let world = &q.rig.world;
        q.rig.runtime.block_on(async {
            tokio::time::pause();
            tokio::time::advance(std::time::Duration::from_secs(61)).await;
            world.until(|world| world.kernel.status(plugin) == Some(Status::Idle)).await;
        });
        let launches = world.fakes.launches.load(Ordering::SeqCst);
        q.send(update, cx);
        changed(&original, &body(&page, cx), GRID);
        q.send(q.need(&second, GRID, cx), cx);
        cx.run_until_parked();
        q.rig.runtime.block_on(tokio::task::yield_now());
        assert_eq!(world.kernel.status(plugin), Some(Status::Idle));
        assert_eq!(world.fakes.launches.load(Ordering::SeqCst), launches);
        assert!(fake::lock(&world.fakes.heard).iter().all(|(_, msg)| {
            !matches!(serde_json::from_str::<Inbound>(msg).unwrap(), Inbound::Rows { .. })
        }));
        q.rig.finish(cx);
    }
}
