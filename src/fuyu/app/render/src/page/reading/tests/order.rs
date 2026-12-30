use std::{cell::Cell, rc::Rc};

use app_kit::{Live, Spec, Theme, install};
use fuyu_view::{
    Amount, Broken, Columns, List, Node, button, check, column, input, list, moment, popover, preview,
    progress, row, table, table_cell, table_column, table_row, text, timeline, toast,
};
use gpui::{AppContext, Context, TestAppContext, Window};

use super::rows;
use crate::{ListEnd, Page, at::At};

fn inspect(cx: &mut TestAppContext, run: impl FnOnce(&mut Page, &mut Window, &mut Context<Page>)) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let (view, cx) = cx.add_window_view(|_, _| Page::new(|_| {}).unread());
    cx.update(|window, cx| view.update(cx, |page, cx| run(page, window, cx)));
}

fn checked(tree: impl Into<Node>) -> Node {
    let tree = tree.into();
    check(&tree).unwrap();
    tree
}

fn journey(reversed: bool) -> Node {
    let trains = column([list("z-trains", 120)]).key("trains");
    let seats = row([list("a-seats", 80).grid(Columns::Count(4))]).key("seats");
    let stops = if reversed { [seats, trains] } else { [trains, seats] };
    checked(column([
        Node::from(progress("进度", Amount::Live("step".into()))),
        column(stops).into(),
        popover("更多", button("更多"), list("0-menu", 6)).into(),
    ]))
}

fn pair(page: &Page) -> [ListEnd; 2] {
    page.body_list_ends().unwrap().try_into().unwrap()
}

#[gpui::test]
fn moving_reused_entities_changes_body_order_but_not_the_legacy_sort(cx: &mut TestAppContext) {
    inspect(cx, |page, window, cx| {
        page.set(journey(false), window, cx);
        let [trains, seats] = pair(page);
        assert_eq!((trains.id.as_str(), trains.total), ("z-trains", 120));
        assert_eq!((seats.id.as_str(), seats.total), ("a-seats", 80));
        assert_eq!(trains.generation.entity, page.list("z-trains").unwrap().entity_id());
        assert_eq!(seats.generation.entity, page.grid("a-seats").unwrap().entity_id());
        let all = page.list_ends().unwrap();
        assert_eq!(all[0].id, "0-menu");
        assert_eq!(all[1..], [seats.clone(), trains.clone()]);

        page.set(journey(true), window, cx);
        let [first, second] = pair(page);
        assert_eq!(first.generation.entity, seats.generation.entity);
        assert_eq!(second.generation.entity, trains.generation.entity);
        assert_ne!(first.generation.revision, seats.generation.revision);
        assert_ne!(second.generation.revision, trains.generation.revision);
        assert_eq!(page.list_ends().unwrap()[1..], [first, second]);
    });
}

#[gpui::test]
fn later_grid_can_finish_first_and_only_the_invalidated_tail_goes_stale(cx: &mut TestAppContext) {
    inspect(cx, |page, window, cx| {
        page.set(journey(false), window, cx);
        let [mut trains, mut seats] = pair(page);
        assert!(!trains.last_loaded && !seats.last_loaded);
        assert!(page.put_rows("a-seats", 40, rows(40..80), window, cx));
        seats.last_loaded = true;
        assert_eq!(pair(page), [trains.clone(), seats.clone()]);
        assert!(page.set_live("step", Live::number(0.5), cx));
        assert_eq!(pair(page), [trains.clone(), seats.clone()]);
        assert!(page.put_rows("z-trains", 80, rows(80..120), window, cx));
        trains.last_loaded = true;
        assert_eq!(pair(page), [trains.clone(), seats.clone()]);

        assert!(page.rows_changed("z-trains", cx));
        assert!(page.kept.lists["z-trains"].rows.contains_key(&119));
        let [pending, unchanged] = pair(page);
        assert_eq!(unchanged, seats);
        assert_eq!(pending.generation.entity, trains.generation.entity);
        assert_ne!(pending.generation.revision, trains.generation.revision);
        assert!(!pending.last_loaded);
        assert!(page.put_rows("z-trains", 0, rows(0..40), window, cx));
        assert_eq!(pair(page), [pending.clone(), seats.clone()]);
        assert!(page.put_rows("z-trains", 80, rows(80..120), window, cx));
        assert_eq!(pair(page), [ListEnd { last_loaded: true, ..pending }, seats]);
    });
}

#[gpui::test]
fn removing_and_rebuilding_a_list_then_switching_to_grid_changes_identity(cx: &mut TestAppContext) {
    inspect(cx, |page, window, cx| {
        let inline = || List::of("z-trains", rows(0..3));
        let single = |page: &Page| {
            let [end]: [ListEnd; 1] = page.body_list_ends().unwrap().try_into().unwrap();
            end
        };
        page.set(checked(inline()), window, cx);
        let original = single(page);
        assert!(original.last_loaded);
        page.set(checked(text("换乘")), window, cx);
        assert_eq!(page.body_list_ends(), Some(vec![]));
        page.set(checked(list("z-trains", 3)), window, cx);
        let rebuilt = single(page);
        assert_ne!(rebuilt.generation.entity, original.generation.entity);
        assert!(!rebuilt.last_loaded);
        page.set(checked(inline().grid(Columns::Count(2))), window, cx);
        let grid = single(page);
        assert_ne!(grid.generation.entity, rebuilt.generation.entity);
        assert_eq!(grid.generation.entity, page.grid("z-trains").unwrap().entity_id());
        assert!(grid.last_loaded);
    });
}

#[test]
fn checked_trees_cannot_supply_a_list_through_a_preview_or_table_cell() {
    let nested = || column([list("nested", 1).grid(Columns::Count(2))]);
    let times = || table("times", [table_column("at", "到达")]);
    let cell = || table_cell("时间").node(nested());
    for tree in [
        Node::from(preview("预览", 60, 40, nested())),
        times().rows([table_row("row", [cell()])]).into(),
        times().totals([cell()]).into(),
    ] {
        assert!(matches!(check(&tree), Err(Broken::Misplaced(..))));
    }
}

#[gpui::test]
fn trigger_and_input_slots_are_inline_but_popup_contents_are_not(cx: &mut TestAppContext) {
    inspect(cx, |page, window, cx| {
        let trigger = column([list("trigger", 1)]).title("车次").foldable("section", false);
        let detail = popover("时刻", trigger, list("popup", 4));
        let field = input("route", "线路").before(detail).after(list("after", 2).grid(Columns::Count(2)));
        page.set(checked(row([Node::from(field), list("main", 3).into()])), window, cx);
        let ends = page.body_list_ends().unwrap();
        assert_eq!(ends.iter().map(|end| end.id.as_str()).collect::<Vec<_>>(), ["trigger", "after", "main"]);
        assert!(page.list("popup").is_some());

        let panel = input("search", "查找").before(list("options", 2));
        let card = column([
            Node::from(popover("提示", text("帮助"), panel).hover()),
            preview("示意", 60, 40, text("路线")).into(),
            toast("hint", "已更新").into(),
            table("times", [table_column("at", "到达")]).totals([table_cell("合计")]).into(),
        ]);
        page.set(checked(card), window, cx);
        assert_eq!(page.body_list_ends(), Some(vec![]));
        assert_eq!(page.list_ends().unwrap()[0].id, "options");
    });
}

#[gpui::test]
fn a_missing_body_entity_never_yields_a_partial_or_empty_answer(cx: &mut TestAppContext) {
    inspect(cx, |page, window, cx| {
        page.set(journey(false), window, cx);
        page.kept.lists.remove("0-menu").unwrap();
        assert_eq!(pair(page)[0].id, "z-trains");
        page.kept.lists.remove("a-seats").unwrap();
        assert_eq!(page.body_list_ends(), None);

        for tree in [
            checked(list("empty", 0).empty(list("missing", 1))),
            checked(table("table", [table_column("at", "到达")]).empty(list("missing", 2))),
            checked(timeline("timeline", []).empty(column([list("missing", 3)]))),
        ] {
            page.set(tree, window, cx);
            assert!(page.list("missing").is_none());
            assert_eq!(page.body_list_ends(), None);
        }
    });
}

#[gpui::test]
fn inactive_empty_states_do_not_add_requirements(cx: &mut TestAppContext) {
    inspect(cx, |page, window, cx| {
        let table = table("table", [table_column("at", "到达")]).rows([table_row("row", ["十点"])]);
        let tree = column([
            Node::from(list("trains", 2).empty(list("fallback", 1))),
            table.empty(list("alternatives", 2)).into(),
            timeline("timeline", [moment("start", 1, "出发")]).empty(list("history", 3)).into(),
            list("grouped", 0).group("end", "终点", 0).empty(list("unused", 1)).into(),
        ]);
        page.set(checked(tree), window, cx);
        let [trains, grouped] = pair(page);
        assert_eq!(trains.id, "trains");
        assert_eq!((grouped.id.as_str(), grouped.total, grouped.last_loaded), ("grouped", 0, false));
    });
}

#[gpui::test]
fn repeated_sampling_neither_requests_rows_nor_changes_the_page(cx: &mut TestAppContext) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let (_, cx) = cx.add_window_view(|_, _| Page::new(|_| {}));
    let sent = Rc::new(Cell::new(0));
    let count = sent.clone();
    let view = cx.update(|window, cx| {
        let view = cx.new(|_| Page::new(move |_| count.set(count.get() + 1)).unread());
        view.update(cx, |page, cx| page.set(journey(false), window, cx));
        view
    });
    cx.run_until_parked();
    let notices = cx.update(|_, cx| cx.new(|cx| {
        let list = view.read(cx).list("z-trains").unwrap();
        let grid = view.read(cx).grid("a-seats").unwrap();
        cx.observe(&view, |n: &mut usize, _, _| *n += 1).detach();
        cx.observe(&list, |n, _, _| *n += 1).detach();
        cx.observe(&grid, |n, _, _| *n += 1).detach();
        0
    }));
    let before = sent.get();
    cx.update(|window, cx| {
        let focus = window.focused(cx);
        let page = view.read(cx);
        let all = page.list_ends().unwrap();
        let list = page.list("z-trains").unwrap();
        let top = list.read(cx).top();
        for _ in 0..3 {
            assert_eq!(pair(page), [all[2].clone(), all[1].clone()]);
        }
        assert_eq!(page.list_ends().unwrap(), all);
        assert_eq!(list.read(cx).top(), top);
        assert!(!At::top(&page.shared).read());
        assert_eq!(window.focused(cx), focus);
    });
    cx.run_until_parked();
    assert_eq!(sent.get(), before);
    cx.update(|_, cx| assert_eq!(*notices.read(cx), 0));
}
