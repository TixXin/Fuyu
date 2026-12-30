use std::ops::Range;

use app_kit::{Live, Spec, Theme, install};
use fuyu_view::{Amount, Columns, List, Node, Row, column, list, progress, row_item, text};
use gpui::{AppContext, Entity, TestAppContext, VisualTestContext};

use crate::{ListEnd, Page, at::At};

mod order;

fn show(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    cx.add_window_view(|_, _| Page::new(|_| {}).unread())
}

fn rows(range: Range<u32>) -> Vec<Row> {
    range.map(|at| row_item(format!("r{at}"), format!("第 {} 项", at + 1))).collect()
}

fn only(page: &Page) -> ListEnd {
    let [end]: [ListEnd; 1] = page.list_ends().unwrap().try_into().unwrap();
    end
}

#[gpui::test]
fn inline_rows_are_loaded_without_marking_the_page_read(cx: &mut TestAppContext) {
    let (view, cx) = show(cx);
    cx.update(|window, cx| view.update(cx, |page, cx| {
        assert_eq!(page.list_ends(), None);
        assert_eq!(page.body_list_ends(), None);
        page.set(text("正文").into(), window, cx);
        assert_eq!(page.list_ends(), Some(vec![]));
        assert_eq!(page.body_list_ends(), Some(vec![]));
        page.set(List::of("items", rows(0..12)).into(), window, cx);
        let end = only(page);
        assert_eq!((end.id.as_str(), end.total, end.last_loaded), ("items", 12, true));
        assert_eq!(end.generation.entity, page.list("items").unwrap().entity_id());
        assert!(!At::top(&page.shared).read());
    }));
}

#[gpui::test]
fn only_the_batch_containing_the_last_row_completes_the_end(cx: &mut TestAppContext) {
    let (view, cx) = show(cx);
    cx.update(|window, cx| view.update(cx, |page, cx| {
        page.set(list("items", 120).into(), window, cx);
        let initial = only(page);
        assert_eq!((initial.total, initial.last_loaded), (120, false));
        for from in [0, 40, 80] {
            assert!(page.put_rows("items", from, rows(from..from + 40), window, cx));
            let end = only(page);
            assert_eq!(end.generation, initial.generation);
            assert_eq!(end.last_loaded, from == 80);
        }
        assert!(!At::top(&page.shared).read());
    }));
}

#[gpui::test]
fn the_last_batch_can_arrive_first_and_survives_progress_and_redraw(cx: &mut TestAppContext) {
    let (view, cx) = show(cx);
    let loaded = cx.update(|window, cx| view.update(cx, |page, cx| {
        let status = progress("进度", Amount::Live("step".into()));
        page.set(column([Node::from(status), list("items", 120).into()]).into(), window, cx);
        assert!(page.put_rows("items", 80, rows(80..120), window, cx));
        let loaded = only(page);
        assert!(loaded.last_loaded);
        assert!(page.set_live("step", Live::number(0.25), cx));
        assert_eq!(only(page), loaded);
        assert!(page.put_rows("items", 0, rows(0..40), window, cx));
        assert_eq!(only(page), loaded);
        loaded
    }));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(only(view.read(cx)), loaded));
}

#[gpui::test]
fn stale_rows_short_replies_and_failures_cannot_supply_the_last_row(cx: &mut TestAppContext) {
    let (view, cx) = show(cx);
    cx.update(|window, cx| view.update(cx, |page, cx| {
        for made in [list("items", 120), list("items", 120).grid(Columns::Count(3))] {
            page.set(made.into(), window, cx);
            assert!(page.put_rows("items", 80, rows(80..120), window, cx));
            let old = only(page);
            assert!(old.last_loaded);
            assert!(page.rows_changed("items", cx));
            let pending = only(page);
            assert_ne!(pending.generation, old.generation);
            assert!(!pending.last_loaded);
            assert!(page.put_rows("items", 0, rows(0..40), window, cx));
            assert_eq!(only(page), pending);
            page.rows_failed("items", 80, cx);
            assert_eq!(only(page), pending);
            assert!(page.put_rows("items", 80, rows(80..119), window, cx));
            assert!(page.put_rows("items", 119, vec![], window, cx));
            assert!(!page.put_rows("items", 119, rows(0..1), window, cx));
            assert_eq!(only(page), pending);
            assert!(page.put_rows("items", 119, rows(119..120), window, cx));
            assert_eq!(only(page), ListEnd { last_loaded: true, ..pending });
        }
    }));
}

#[gpui::test]
fn generations_distinguish_reused_recreated_and_unrelated_lists(cx: &mut TestAppContext) {
    let (view, cx) = show(cx);
    let card = || List::of("items", rows(0..12));
    cx.update(|window, cx| {
        let first = view.update(cx, |page, cx| {
            page.set(card().into(), window, cx);
            only(page)
        });
        let other = cx.new(|_| Page::new(|_| {}));
        other.update(cx, |page, cx| page.set(card().into(), window, cx));
        assert_ne!(only(other.read(cx)).generation, first.generation);
        view.update(cx, |page, cx| {
            page.set(list("items", 12).into(), window, cx);
            let next = only(page);
            assert_ne!(next.generation, first.generation);
            assert!(!next.last_loaded);
            assert!(page.put_rows("items", 0, rows(0..12), window, cx));
            assert_eq!(only(page), ListEnd { last_loaded: true, ..next });
            page.set(text("另一张卡").into(), window, cx);
            assert_eq!(page.list_ends(), Some(vec![]));
            page.set(card().into(), window, cx);
            let rebuilt = only(page);
            assert_ne!(rebuilt.generation, first.generation);
            page.set(card().grid(Columns::Count(2)).into(), window, cx);
            let grid = only(page);
            assert_ne!(grid.generation, rebuilt.generation);
            assert_eq!(grid.generation.entity, page.grid("items").unwrap().entity_id());
            assert!(grid.last_loaded);
        });
    });
}

#[gpui::test]
fn an_empty_list_and_a_pending_grid_are_independent(cx: &mut TestAppContext) {
    let (view, cx) = show(cx);
    cx.update(|window, cx| view.update(cx, |page, cx| {
        let grid = list("items", 12).grid(Columns::Count(2));
        page.set(column([grid, list("empty", 0)]).into(), window, cx);
        let ends = page.list_ends().unwrap();
        let states: Vec<_> = ends.iter().map(|end| (end.id.as_str(), end.total, end.last_loaded)).collect();
        assert_eq!(states, [("empty", 0, false), ("items", 12, false)]);
        assert_eq!(page.body_list_ends().unwrap(), [ends[1].clone(), ends[0].clone()]);
        assert!(page.put_rows("items", 0, rows(0..12), window, cx));
        let loaded = page.list_ends().unwrap();
        assert_eq!(loaded[0], ends[0]);
        assert!(loaded[1].last_loaded);
        assert!(page.rows_changed("empty", cx));
        assert_eq!(page.list_ends().unwrap()[1], loaded[1]);
    }));
}

#[gpui::test]
fn a_still_page_has_no_evidence_even_when_its_truncated_list_is_full(cx: &mut TestAppContext) {
    let (_, cx) = show(cx);
    cx.update(|window, cx| {
        let still = cx.new(|_| Page::with_sender(None));
        still.update(cx, |page, cx| {
            page.set(List::of("items", rows(0..40)).into(), window, cx);
            assert!(page.list("items").is_some());
            assert_eq!(page.list_ends(), None);
            assert_eq!(page.body_list_ends(), None);
        });
    });
}

#[gpui::test]
fn observers_can_sample_after_set_fill_invalidation_and_removal(cx: &mut TestAppContext) {
    let (view, cx) = show(cx);
    let seen = cx.update(|_, cx| cx.new(|cx| {
        cx.observe(&view, |seen: &mut Vec<Vec<ListEnd>>, page, cx| {
            let ends = page.read(cx).list_ends().unwrap();
            if seen.last() != Some(&ends) {
                seen.push(ends);
            }
        }).detach();
        Vec::new()
    }));
    cx.update(|window, cx| view.update(cx, |page, cx| page.set(list("items", 120).into(), window, cx)));
    cx.update(|window, cx| view.update(cx, |page, cx| assert!(page.put_rows("items", 80, rows(80..120), window, cx))));
    cx.update(|_, cx| view.update(cx, |page, cx| assert!(page.rows_changed("items", cx))));
    cx.update(|window, cx| view.update(cx, |page, cx| page.set(text("正文").into(), window, cx)));
    cx.run_until_parked();
    cx.update(|_, cx| {
        let seen = seen.read(cx);
        assert_eq!(seen.len(), 4);
        assert!(!seen[0][0].last_loaded);
        assert!(seen[1][0].last_loaded);
        assert!(!seen[2][0].last_loaded);
        assert_ne!(seen[0][0].generation, seen[2][0].generation);
        assert!(seen[3].is_empty());
    });
}
