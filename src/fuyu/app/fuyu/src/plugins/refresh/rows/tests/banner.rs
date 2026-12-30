use std::ops::Range as Span;

use app_kit::list::ListEvent;
use fuyu_view::{Banner, Columns, Level, button, column, list, row_item, text};
use gpui::EventEmitter;
use serde_json::json;

use super::*;

fn card(name: &str) -> Banner {
    let rows = |list: &str| (0..40).map(|n| {
        row_item(format!("{list}-{n}"), format!("第 {n} 项")).extra(text("待审批"))
    }).collect();
    let items = list(ITEMS, 120).name("清单").with_rows(rows(ITEMS));
    let grid = list(TILES, 41).name("宫格").grid(Columns::Count(2)).with_rows(rows(TILES));
    Banner::new().with_level(Level::Urgent).with_title(name.into())
        .with_content(Some(Box::new(column([items, grid]).into())))
        .with_buttons(vec![button("同意").on(true).seals("draft").after_reading()])
}

impl Rig {
    fn change_card(&self, at: &At, card: Option<Banner>) -> Msg {
        let input = card.map(|card| json!(card));
        self.runtime.block_on(self.world.kernel.command(ID, &at.surface.id, input)).unwrap();
        let mut news = fake::lock(&self.world.news);
        let index = news.iter().position(|notice| matches!(notice, News::Placed { plugin, surface }
            if *plugin == at.plugin && *surface == at.surface)).unwrap();
        Msg::News(news.remove(index))
    }

    fn deliver(&self, change: Msg, cx: &mut TestAppContext) {
        self.send(change, cx);
        cx.run_until_parked();
    }

    fn post(&self, at: &At, title: &str, cx: &mut TestAppContext) -> Entity<Page> {
        self.deliver(self.change_card(at, Some(card(title))), cx);
        let revision = self.world.kernel.banner_revision(ID, &at.surface.id).unwrap();
        assert_eq!(self.bridge.drawn_revision(at), Some(revision));
        assert!(!self.bridge.failed.borrow().contains(at));
        self.page(at)
    }

    fn front(&self, at: &At, cx: &mut TestAppContext) {
        self.island.update(cx, |island, _, _| {
            let shown = island.desk().banners().shown().unwrap();
            assert!(shown.is(ID, &at.surface.id) && shown.is_request());
            assert_eq!(Some(shown.revision), self.bridge.drawn_revision(at));
        }).unwrap();
        assert!(self.bridge.active(at));
    }

    fn pending(&self, at: &At, expected: usize) {
        let refresh = self.bridge.refresh.borrow();
        let tree = refresh.versions.get(at).and_then(|versions| versions.tree.as_ref());
        let total: usize = tree.into_iter().flat_map(|tree| tree.pending.values()).map(HashMap::len).sum();
        assert_eq!(total, expected, "{} 在途区间数", at.name());
    }

    fn control(&self, command: &str) {
        self.runtime.block_on(self.world.kernel.command(ID, command, None)).unwrap();
    }
}

fn emit<T: EventEmitter<ListEvent> + 'static>(entity: Entity<T>, range: Span<usize>, cx: &mut TestAppContext) {
    let count = Rc::new(Cell::new(0));
    let seen = count.clone();
    let expected = range.clone();
    let _watch = cx.update(|cx| cx.subscribe(&entity, move |_, event: &ListEvent, _| {
        if let ListEvent::Need(asked) = event {
            assert_eq!(asked, &expected);
            seen.set(seen.get() + 1);
        }
    }));
    cx.update(|cx| entity.update(cx, |_, cx| cx.emit(ListEvent::Need(range))));
    cx.run_until_parked();
    assert_eq!(count.get(), 1);
}

fn need(page: &Entity<Page>, list: &str, range: Span<usize>, cx: &mut TestAppContext) {
    match list {
        ITEMS => emit(cx.read(|cx| page.read(cx).list(ITEMS).unwrap()), range, cx),
        TILES => emit(cx.read(|cx| page.read(cx).grid(TILES).unwrap()), range, cx),
        _ => unreachable!(),
    }
}

fn tails(page: &Entity<Page>, items: bool, tiles: bool, cx: &TestAppContext) {
    let ends = cx.read(|cx| page.read(cx).list_ends().unwrap());
    let got: Vec<_> = ends.iter().map(|end| (end.id.as_str(), end.total, end.last_loaded)).collect();
    assert_eq!(got, [(ITEMS, 120, items), (TILES, 41, tiles)]);
}

#[gpui::test]
fn shown_and_promoted_cards_route_the_first_need_and_accept_ranges_in_reverse(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        for queued in [false, true] {
            let rig = Rig::new(cx, kind);
            let first = At::new(ID, Point::Banner, "other");
            let at = At::new(ID, Point::Banner, "ask");
            if queued {
                rig.post(&first, "先到", cx);
            }
            let page = rig.post(&at, "待审", cx);
            tails(&page, false, false, cx);
            if queued {
                rig.front(&first, cx);
                assert!(!rig.bridge.active(&at));
                need(&page, ITEMS, 40..80, cx);
                need(&page, TILES, 40..41, cx);
                rig.pending(&at, 0);
                rig.flush(cx);
                rig.expect(&[]);
                rig.deliver(rig.change_card(&first, None), cx);
                assert_eq!(rig.page(&at).entity_id(), page.entity_id());
            }
            rig.front(&at, cx);
            let calls = [
                ("a", &at, ITEMS, 40, 80), ("a", &at, ITEMS, 80, 120), ("a", &at, TILES, 40, 41),
            ];
            rig.control("delay");
            need(&page, ITEMS, 40..80, cx);
            rig.pending(&at, 1);
            rig.expect(&[]);
            rig.flush(cx);
            rig.expect(&calls[..1]);
            hits(&page, &[], &[1], cx);
            need(&page, ITEMS, 80..120, cx);
            rig.pending(&at, 2);
            rig.flush(cx);
            rig.expect(&calls[..2]);
            rig.pending(&at, 1);
            hits(&page, &[2], &[1], cx);
            tails(&page, true, false, cx);
            need(&page, TILES, 40..41, cx);
            rig.pending(&at, 2);
            rig.flush(cx);
            hits(&page, &[2, 3], &[1], cx);
            tails(&page, true, true, cx);
            rig.control("release");
            rig.flush(cx);
            rig.pending(&at, 0);
            rig.expect(&calls);
            hits(&page, &[1, 2, 3], &[], cx);
            tails(&page, true, true, cx);
            rig.finish(cx);
        }
    }
}

#[gpui::test]
fn a_repost_blocks_old_work_even_before_the_placement_notice_reaches_the_island(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let at = At::new(ID, Point::Banner, "ask");
        let old = rig.post(&at, "旧卡", cx);
        rig.front(&at, cx);
        let queued = rig.event(&at, ITEMS, 40, 80);
        let waiting = rig.start(&at, TILES, 40, 41, cx);
        let success = rig.reply(&at, ITEMS, 80, 120, cx);
        rig.fail();
        let failure = rig.reply(&at, ITEMS, 40, 80, cx);
        let calls = [("a", &at, ITEMS, 80, 120), ("a", &at, ITEMS, 40, 80)];
        rig.pending(&at, 3);
        rig.expect(&calls);

        let replacement = rig.change_card(&at, Some(card("新卡")));
        assert_ne!(rig.world.kernel.banner_revision(ID, "ask"), rig.bridge.drawn_revision(&at));
        let seen = notices(&old, cx);
        rig.send(success, cx);
        rig.send(failure, cx);
        assert_eq!(seen.get(), 0);
        if let Some(reply) = rig.runtime.block_on(waiting) {
            assert!(matches!(&reply, Msg::Rows { rows: None, .. }));
            rig.send(reply, cx);
        }
        rig.send(rig.event(&at, TILES, 40, 41), cx);
        rig.pending(&at, 0);
        need(&old, ITEMS, 40..80, cx);
        rig.pending(&at, 0);
        rig.flush(cx);
        rig.expect(&calls);
        hits(&old, &[], &[1, 2], cx);
        tails(&old, false, false, cx);

        rig.deliver(replacement, cx);
        let new = rig.page(&at);
        assert_ne!(old.entity_id(), new.entity_id());
        rig.front(&at, cx);
        rig.send(queued, cx);
        need(&old, ITEMS, 40..80, cx);
        rig.pending(&at, 0);
        need(&new, ITEMS, 40..80, cx);
        rig.pending(&at, 1);
        rig.flush(cx);
        rig.expect(&[calls[0], calls[1], calls[1]]);
        hits(&new, &[3], &[1, 2], cx);
        rig.finish(cx);
    }
}

#[gpui::test]
fn an_inherited_revision_cannot_borrow_the_same_version_install_even_on_first_draw(cx: &mut TestAppContext) {
    for (before, after) in UPDATES {
        let rig = Rig::new(cx, before);
        let at = At::new(ID, Point::Banner, "ask");
        let other = At::new(ID, Point::Banner, "other");
        let old = rig.post(&at, "原卡", cx);
        let revision = rig.bridge.drawn_revision(&at).unwrap();
        let waiting = rig.start(&at, ITEMS, 40, 80, cx);
        let success = rig.reply(&at, TILES, 40, 41, cx);
        rig.fail();
        let failure = rig.reply(&at, ITEMS, 80, 120, cx);
        let queued = rig.event(&at, ITEMS, 40, 80);
        let calls = [("a", &at, TILES, 40, 41), ("a", &at, ITEMS, 80, 120)];
        let unseen = rig.change_card(&other, Some(card("迟到的卡")));
        let inherited = rig.world.kernel.banner_revision(ID, "other").unwrap();
        rig.install("b", after);
        assert_eq!(rig.world.kernel.banner_revision(ID, "ask"), Some(revision));
        assert_eq!(rig.world.kernel.banner_revision(ID, "other"), Some(inherited));
        let launches = rig.world.fakes.launches.load(SeqCst);
        let seen = notices(&old, cx);
        rig.send(queued, cx);
        rig.send(success, cx);
        rig.send(failure, cx);
        if let Some(reply) = rig.runtime.block_on(waiting) {
            assert!(matches!(&reply, Msg::Rows { rows: None, .. }));
            rig.send(reply, cx);
        }
        assert_eq!(seen.get(), 0);
        need(&old, ITEMS, 40..80, cx);
        rig.pending(&at, 0);
        assert_eq!(rig.world.fakes.launches.load(SeqCst), launches);
        rig.flush(cx);
        rig.expect(&calls);
        tails(&old, false, false, cx);
        hits(&old, &[], &[1, 2], cx);

        rig.deliver(unseen, cx);
        let inherited_page = rig.page(&other);
        assert_eq!(rig.bridge.drawn_revision(&other), Some(inherited));
        assert!(!rig.bridge.refresh.borrow().has_installed_tree(&other));
        rig.deliver(rig.change_card(&at, None), cx);
        rig.front(&other, cx);
        need(&inherited_page, ITEMS, 40..80, cx);
        need(&inherited_page, TILES, 40..41, cx);
        rig.pending(&other, 0);
        rig.flush(cx);
        rig.expect(&calls);
        let fresh = rig.post(&other, "迟到的卡", cx);
        assert_ne!(rig.bridge.drawn_revision(&other), Some(inherited));
        need(&fresh, TILES, 40..41, cx);
        rig.flush(cx);
        rig.expect(&[calls[0], calls[1], ("b", &other, TILES, 40, 41)]);
        hits(&fresh, &[3], &[1, 2], cx);
        hits(&inherited_page, &[], &[3], cx);
        rig.finish(cx);
    }
}

#[gpui::test]
fn late_success_and_failure_do_not_consume_identical_ranges_on_a_new_card(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let at = At::new(ID, Point::Banner, "ask");
        let old = rig.post(&at, "上一版", cx);
        let old_success = rig.reply(&at, TILES, 40, 41, cx);
        rig.fail();
        let old_failure = rig.reply(&at, ITEMS, 40, 80, cx);
        let new = rig.post(&at, "下一版", cx);
        assert_ne!(old.entity_id(), new.entity_id());
        let success = rig.reply(&at, TILES, 40, 41, cx);
        rig.fail();
        let failure = rig.reply(&at, ITEMS, 40, 80, cx);
        let seen = notices(&new, cx);
        rig.send(old_failure, cx);
        rig.send(old_success, cx);
        assert_eq!(seen.get(), 0);
        rig.pending(&at, 2);
        hits(&new, &[], &[1, 3], cx);
        rig.send(failure, cx);
        assert_eq!(seen.get(), 1);
        rig.send(success, cx);
        rig.pending(&at, 0);
        hits(&old, &[], &[1, 3], cx);
        hits(&new, &[3], &[1], cx);
        tails(&new, false, true, cx);
        let grid = ("a", &at, TILES, 40, 41);
        let items = ("a", &at, ITEMS, 40, 80);
        rig.expect(&[grid, items, grid, items]);
        rig.finish(cx);
    }
}

#[gpui::test]
fn withdrawing_one_card_leaves_the_same_range_on_another_card_in_flight(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let one = At::new(ID, Point::Banner, "ask");
        let two = At::new(ID, Point::Banner, "other");
        let old = rig.post(&one, "甲", cx);
        let other = rig.post(&two, "乙", cx);
        rig.front(&one, cx);
        let waiting = rig.start(&one, TILES, 40, 41, cx);
        let late = rig.reply(&one, ITEMS, 40, 80, cx);
        rig.island.update(cx, |island, window, cx| island.bring_up(ID, "other", window, cx)).unwrap();
        cx.run_until_parked();
        rig.front(&two, cx);
        rig.control("delay");
        need(&other, ITEMS, 40..80, cx);
        rig.flush(cx);
        rig.pending(&one, 2);
        rig.pending(&two, 1);
        assert!(!rig.bridge.refresh.borrow().shown.contains_key(&one));
        rig.deliver(rig.change_card(&one, None), cx);
        assert!(rig.bridge.element(&one).is_none());
        assert!(!rig.bridge.refresh.borrow().has_installed_tree(&one));
        assert!(rig.runtime.block_on(waiting).is_none());
        rig.send(late, cx);
        need(&old, ITEMS, 40..80, cx);
        rig.pending(&two, 1);
        rig.control("release");
        rig.flush(cx);
        rig.pending(&two, 0);
        hits(&old, &[], &[1, 2], cx);
        hits(&other, &[2], &[1], cx);
        rig.expect(&[("a", &one, ITEMS, 40, 80), ("a", &two, ITEMS, 40, 80)]);
        rig.finish(cx);
    }
}

#[gpui::test]
fn a_placeholder_a_bodyless_card_and_a_refusal_leave_no_row_owner(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let at = At::new(ID, Point::Banner, "ask");
        let old = rig.post(&at, "旧正文", cx);
        let waiting = rig.start(&at, ITEMS, 40, 80, cx);
        let invalid = card("坏正文").with_content(Some(Box::new(button("").into())));
        rig.deliver(rig.change_card(&at, Some(invalid)), cx);
        assert!(rig.bridge.failed.borrow().contains(&at));
        assert!(!rig.bridge.refresh.borrow().has_installed_tree(&at));
        assert!(rig.runtime.block_on(waiting).is_none());
        let placeholder = rig.page(&at);
        assert!(rig.bridge.refresh.borrow().row_version(&at, placeholder.entity_id(), ITEMS).is_none());
        need(&old, ITEMS, 40..80, cx);

        let previous = rig.post(&at, "有正文", cx);
        let late = rig.reply(&at, ITEMS, 80, 120, cx);
        rig.deliver(rig.change_card(&at, Some(card("仅按钮").with_content(None))), cx);
        rig.front(&at, cx);
        assert!(rig.bridge.element(&at).is_none());
        assert!(!rig.bridge.refresh.borrow().has_installed_tree(&at));
        rig.send(late, cx);
        need(&previous, TILES, 40..41, cx);
        hits(&previous, &[], &[1], cx);

        rig.post(&at, "再发", cx);
        let refused = card("不显示").with_level(Level::Ambient);
        rig.deliver(rig.change_card(&at, Some(refused)), cx);
        assert!(rig.bridge.element(&at).is_none());
        assert!(!rig.bridge.refresh.borrow().has_installed_tree(&at));
        assert!(rig.bridge.drawn_revision(&at).is_none());
        rig.flush(cx);
        rig.expect(&[("a", &at, ITEMS, 80, 120)]);
        rig.finish(cx);
    }
}
