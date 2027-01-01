mod banner;
mod cache;
mod fixture;
mod surfaces;

use std::{cell::Cell, rc::Rc, sync::atomic::Ordering::SeqCst};

use app_kernel::{News, Why};
use app_render::Event;
use app_shell_ui::{Island, Room};
use fuyu_api::{PluginRuntime::{self, Node as NodeRuntime, Rust}, Surface};
use gpui::TestAppContext;

use super::*;
use crate::offer::fake;
use fixture::{Rig, hits};

const ID: &str = "@demo/rows";
const ITEMS: &str = "items";
const TILES: &str = "tiles";
const UPDATES: [(PluginRuntime, PluginRuntime); 4] = [
    (Rust, Rust), (NodeRuntime, NodeRuntime), (Rust, NodeRuntime), (NodeRuntime, Rust),
];

fn notices(page: &Entity<Page>, cx: &mut TestAppContext) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let seen = count.clone();
    cx.update(|cx| {
        let list = page.read(cx).list(ITEMS).unwrap();
        cx.observe(&list, move |_, _| seen.set(seen.get() + 1)).detach();
    });
    count
}

#[gpui::test]
fn replacing_the_package_before_dispatch_or_after_a_reply_never_retargets_rows(cx: &mut TestAppContext) {
    for (before, after) in UPDATES {
        let rig = Rig::new(cx, before);
        let at = rig.draw(cx);
        let page = rig.page(&at);
        let queued = rig.event(&at, ITEMS, 40, 80);
        let waiting = rig.start(&at, ITEMS, 80, 120, cx);
        let success = rig.reply(&at, ITEMS, 120, 160, cx);
        rig.fail();
        let failure = rig.reply(&at, ITEMS, 160, 163, cx);
        let seen = notices(&page, cx);
        let calls = [("a", &at, ITEMS, 120, 160), ("a", &at, ITEMS, 160, 163)];
        rig.expect(&calls);
        rig.install("b", after);
        let launches = rig.world.fakes.launches.load(SeqCst);
        rig.send(queued, cx);
        rig.emit(&at, 40, 80, cx);
        let refused = rig.runtime.block_on(waiting).unwrap();
        assert!(matches!(&refused, Msg::Rows { rows: None, .. }));
        rig.send(refused, cx);
        rig.send(failure, cx);
        cx.run_until_parked();
        assert_eq!(rig.world.fakes.launches.load(SeqCst), launches);
        rig.flush(cx);
        rig.expect(&calls);
        assert_eq!(seen.get(), 0);
        rig.install("a", before);
        rig.send(success, cx);
        rig.emit(&at, 80, 120, cx);
        rig.flush(cx);
        assert_eq!(seen.get(), 0);
        rig.expect(&calls);
        hits(&page, &[], &[1, 2], cx);
        rig.draw(cx);
        assert_eq!(page.entity_id(), rig.page(&at).entity_id());
        rig.emit(&at, 160, 163, cx);
        rig.flush(cx);
        rig.expect(&[calls[0], calls[1], ("a", &at, ITEMS, 160, 163)]);
        hits(&page, &[3], &[1, 2], cx);
        rig.finish(cx);
    }
}

#[gpui::test]
fn cancel_and_stop_invalidate_queued_unpolled_and_buffered_work_on_a_reused_page(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let at = rig.draw(cx);
        let page = rig.page(&at);
        let queued = rig.event(&at, ITEMS, 40, 80);
        let waiting = rig.start(&at, ITEMS, 80, 120, cx);
        let old = rig.reply(&at, ITEMS, 160, 163, cx);
        cx.update(|cx| rig.bridge.surface_seen(&at, false, cx));
        let zero = rig.event(&at, ITEMS, 40, 80);
        assert_eq!(rig.bridge.refresh.borrow().version(&at, ITEMS), 0);
        rig.bridge.shown.borrow_mut().insert(at.clone());
        rig.emit(&at, 40, 80, cx);
        assert!(rig.runtime.block_on(waiting).is_none());
        rig.draw(cx);
        assert_eq!(page.entity_id(), rig.page(&at).entity_id());
        let new = rig.reply(&at, ITEMS, 160, 163, cx);
        for msg in [queued, zero, old, new] { rig.send(msg, cx); }
        rig.flush(cx);
        let ask = ("a", &at, ITEMS, 160, 163);
        rig.expect(&[ask, ask]);
        hits(&page, &[2], &[1], cx);
        let buffered = rig.reply(&at, ITEMS, 80, 120, cx);
        let pending = rig.start(&at, ITEMS, 40, 80, cx);
        rig.runtime.block_on(rig.world.kernel.turn_off(ID, Why::User)).unwrap();
        rig.send(buffered, cx);
        hits(&page, &[2], &[3], cx);
        rig.bridge.refresh.borrow_mut().stop(ID);
        rig.runtime.block_on(rig.world.kernel.turn_on(ID)).unwrap();
        assert!(rig.runtime.block_on(pending).is_none());
        rig.emit(&at, 40, 80, cx);
        rig.flush(cx);
        rig.expect(&[ask, ask, ("a", &at, ITEMS, 80, 120)]);
        rig.finish(cx);
    }
}

#[gpui::test]
fn independent_ranges_can_finish_backwards_and_only_the_changed_list_restarts(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let at = rig.draw(cx);
        let page = rig.page(&at);
        let first = rig.reply(&at, ITEMS, 40, 80, cx);
        let last = rig.reply(&at, ITEMS, 160, 163, cx);
        rig.send(last, cx);
        hits(&page, &[2], &[1], cx);
        rig.send(first, cx);
        hits(&page, &[1, 2], &[], cx);

        let tiles = rig.reply(&at, TILES, 0, 2, cx);
        let queued = rig.event(&at, ITEMS, 120, 160);
        let waiting = rig.start(&at, ITEMS, 40, 80, cx);
        rig.fail();
        let failure = rig.reply(&at, ITEMS, 80, 120, cx);
        rig.change(&at, cx);
        assert!(rig.runtime.block_on(waiting).is_none());
        let current = rig.reply(&at, ITEMS, 80, 120, cx);
        let seen = notices(&page, cx);
        rig.send(failure, cx);
        rig.send(queued, cx);
        assert_eq!(seen.get(), 0);
        rig.send(tiles, cx);
        rig.send(current, cx);
        rig.flush(cx);
        hits(&page, &[3, 5], &[4], cx);
        rig.expect(&[
            ("a", &at, ITEMS, 40, 80), ("a", &at, ITEMS, 160, 163), ("a", &at, TILES, 0, 2),
            ("a", &at, ITEMS, 80, 120), ("a", &at, ITEMS, 80, 120),
        ]);
        rig.finish(cx);
    }
}

#[gpui::test]
fn a_placeholder_never_owns_the_previous_tree_or_its_pending_failure(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, NodeRuntime);
    let at = rig.draw(cx);
    let page = rig.page(&at);
    rig.fail();
    let reply = rig.reply(&at, ITEMS, 40, 80, cx);
    let pending = rig.paint(&at, Err(Issue::Paused));
    rig.emit(&at, 80, 120, cx);
    rig.flush(cx);
    rig.send(pending, cx);
    assert!(rig.bridge.failed.borrow().contains(&at));
    assert!(rig.bridge.refresh.borrow().row_version(&at, page.entity_id(), ITEMS).is_none());
    rig.draw(cx);
    assert_eq!(rig.page(&at).entity_id(), page.entity_id());
    let seen = notices(&page, cx);
    rig.send(reply, cx);
    assert_eq!(seen.get(), 0);
    rig.emit(&at, 40, 80, cx);
    rig.flush(cx);
    rig.expect(&[("a", &at, ITEMS, 40, 80); 2]);
    hits(&page, &[2], &[1], cx);
    rig.finish(cx);
}

#[gpui::test]
fn repeated_starts_and_bad_ranges_cannot_consume_the_next_answer(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Rust);
    let at = rig.draw(cx);
    let page = rig.page(&at);
    for (list, from, to) in [("missing", 0, 40), (ITEMS, 80, 80), (ITEMS, 160, 164)] {
        rig.send(rig.event(&at, list, from, to), cx);
    }
    let old = rig.reply(&at, ITEMS, 40, 80, cx);
    rig.fail();
    let failure = rig.reply(&at, ITEMS, 40, 60, cx);
    let current = rig.reply(&at, ITEMS, 40, 80, cx);
    let seen = notices(&page, cx);
    rig.send(old, cx);
    rig.send(failure, cx);
    assert_eq!(seen.get(), 0);
    rig.send(current, cx);
    hits(&page, &[3], &[1, 2], cx);
    rig.wrong_start();
    let wrong = rig.reply(&at, ITEMS, 160, 163, cx);
    let seen = notices(&page, cx);
    rig.send(wrong, cx);
    assert_eq!(seen.get(), 1);
    rig.flush(cx);
    hits(&page, &[3], &[4], cx);
    let ask = ("a", &at, ITEMS, 40, 80);
    rig.expect(&[ask, ("a", &at, ITEMS, 40, 60), ask, ("a", &at, ITEMS, 160, 163)]);
    rig.finish(cx);
}
