use std::cell::RefCell;

use gpui::{AppContext, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point};

use super::*;
use crate::testing::{Log, Seen, show};

fn numbered(from: usize, count: usize) -> Vec<Row> {
    (from..from + count).map(|at| Row { presses: true, ..Row::new(format!("c{at}"), format!("第 {at} 张")) }).collect()
}

#[derive(Clone, Debug, PartialEq)]
enum Told {
    Event(ListEvent),
    Done(ListDone),
}

fn drawn(cx: &mut TestAppContext, spec: GridSpec, ways: Ways, wide: f32) -> (Entity<Grid>, Log<Told>, &mut VisualTestContext) {
    let log = Log::default();
    let (events, done) = (log.clone(), log.clone());
    let made = Rc::new(RefCell::new(None));
    let kept = Rc::clone(&made);
    let total = spec.total;
    let cx = show(cx, move |_, cx| {
        let grid = kept.borrow_mut().get_or_insert_with(|| cx.new(|cx| Grid::new(spec.clone(), cx))).clone();
        div().w(px(wide)).h(px(400.0)).child(grid)
    });
    let grid: Entity<Grid> = made.borrow().clone().expect("the grid was drawn");
    cx.update(|window, cx| {
        cx.subscribe(&grid, move |_, event: &ListEvent, _| events.add(Told::Event(event.clone()))).detach();
        cx.subscribe(&grid, move |_, event: &ListDone, _| done.add(Told::Done(event.clone()))).detach();
        grid.update(cx, |grid, cx| {
            grid.set_ways(ways, cx);
            grid.put_rows(0, numbered(0, total.min(40)), cx);
        });
        window.focus(&grid.focus_handle(cx), cx);
    });
    cx.redraw();
    cx.redraw();
    log.take();
    (grid, log, cx)
}

fn by(columns: usize, total: usize) -> GridSpec {
    GridSpec { name: "截图".into(), total, columns: Columns::Count(columns), ..GridSpec::default() }
}

fn group(id: &'static str, count: usize) -> Group {
    Group { id: id.into(), title: id.into(), count, collapsed: false }
}

fn inside(cx: &mut VisualTestContext, name: &str, share: f64) -> gpui::Point<Pixels> {
    let node = cx.need(Role::GridCell, name).bounds().expect("it has a place");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    point(px(((node.x0 + (node.x1 - node.x0) * share) / scale) as f32), px(((node.y0 + node.y1) / 2.0 / scale) as f32))
}

fn pressed(at: usize) -> Told {
    Told::Event(ListEvent::Press { id: format!("c{at}").into(), at })
}

fn moved(id: &'static str, group: &'static str, before: Option<&'static str>) -> Told {
    Told::Done(ListDone::Move { id: id.into(), group: group.into(), before: before.map(Into::into) })
}

fn picks(ids: &[&'static str]) -> Told {
    Told::Done(ListDone::Picks(ids.iter().map(|id| (*id).into()).collect()))
}

#[test]
fn huge_column_counts_still_split_a_long_list_into_bounded_lines() {
    let lines = lines(100_000, &[], &HashSet::new(), usize::MAX);
    assert_eq!(lines.first(), Some(&Line::Cells(0..32)));
    assert_eq!(lines.last(), Some(&Line::Cells(99_968..100_000)));
    assert_eq!(lines.len(), 3_125);
}

#[gpui::test]
fn zero_width_and_zero_gap_fall_back_to_one_column(cx: &mut TestAppContext) {
    let spec = GridSpec { columns: Columns::Least(0.0), gap: Size::None, ..by(1, 3) };
    let (grid, _, cx) = drawn(cx, spec, Ways::default(), 330.0);
    assert_eq!(cx.update(|_, cx| grid.read(cx).columns), 1);
}

#[test]
fn cells_are_laid_out_line_by_line_and_never_share_a_line_with_another_group() {
    let groups = [group("a", 4), group("b", 1)];
    let all = lines(7, &groups, &HashSet::new(), 3);
    assert_eq!(all, [Line::Head(0), Line::Cells(0..3), Line::Cells(3..4), Line::Head(1), Line::Cells(4..5), Line::Cells(5..7)]);
    let some = lines(5, &groups, &HashSet::from(["a".into()]), 3);
    assert_eq!(some, [Line::Head(0), Line::Head(1), Line::Cells(4..5)]);
    assert!(lines(0, &[], &HashSet::new(), 3).is_empty());
}

#[test]
fn arrows_keep_the_column_and_step_over_folded_groups() {
    let groups = [group("a", 4), group("b", 3)];
    let all = lines(7, &groups, &HashSet::new(), 3);
    let go = |from: Spot, way: Way, column: usize| step(&all, from, way, column).expect("there are cells");
    assert_eq!(go(Spot::Cell(2), Way::Down(1), 2), Spot::Cell(3));
    assert_eq!(go(Spot::Cell(3), Way::Down(1), 2), Spot::Head(1));
    assert_eq!(go(Spot::Head(1), Way::Down(1), 2), Spot::Cell(6));
    assert_eq!(go(Spot::Cell(3), Way::Right, 0), Spot::Cell(4));
    assert_eq!(go(Spot::Cell(4), Way::Left, 0), Spot::Cell(3));
    assert_eq!(go(Spot::Cell(6), Way::Right, 0), Spot::Cell(6));
    assert_eq!(go(Spot::Cell(0), Way::Left, 0), Spot::Cell(0));
    assert_eq!(go(Spot::Cell(0), Way::Last, 0), Spot::Cell(6));
    let folded = lines(9, &[group("a", 4), group("b", 3), group("c", 2)], &HashSet::from(["b".into()]), 3);
    assert_eq!(step(&folded, Spot::Cell(3), Way::Right, 0), Some(Spot::Cell(7)));
    assert_eq!(step(&folded, Spot::Cell(7), Way::Left, 0), Some(Spot::Cell(3)));
}

#[gpui::test]
fn arrows_walk_the_cells_and_enter_presses_one(cx: &mut TestAppContext) {
    let (_, log, cx) = drawn(cx, by(3, 8), Ways::default(), 330.0);
    cx.keys("right down enter");
    assert_eq!(log.take(), [pressed(4)]);
    cx.keys("down down enter");
    assert_eq!(log.take(), [pressed(7)]);
    cx.press(Role::GridCell, "第 2 张");
    assert_eq!(log.take(), [pressed(2)]);
}

#[gpui::test]
fn releasing_a_cell_after_reordering_uses_the_original_id(cx: &mut TestAppContext) {
    let (grid, log, cx) = drawn(cx, by(2, 2), Ways::default(), 330.0);
    let position = inside(cx, "第 0 张", 0.5);
    cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| {
        let rows = [1, 0].into_iter().flat_map(|at| numbered(at, 1)).collect();
        grid.update(cx, |grid, cx| grid.put_rows(0, rows, cx));
        window.dispatch_event(gpui::PlatformInput::MouseUp(gpui::MouseUpEvent { position, button: MouseButton::Left, modifiers: Modifiers::default(), click_count: 1 }), cx);
    });
    cx.run_until_parked();
    assert_eq!(log.take(), [Told::Event(ListEvent::Press { id: "c0".into(), at: 1 })]);
}

#[gpui::test]
fn columns_follow_the_width(cx: &mut TestAppContext) {
    let spec = GridSpec { columns: Columns::Least(100.0), ..by(1, 12) };
    let (grid, _, cx) = drawn(cx, spec.clone(), Ways::default(), 330.0);
    assert_eq!(cx.update(|_, cx| grid.read(cx).columns), 3);
    assert!(cx.node(Role::GridCell, "第 11 张").is_some());
    let first = cx.need(Role::GridCell, "第 0 张").bounds().expect("it has a place");
    let next = cx.need(Role::GridCell, "第 1 张").bounds().expect("it has a place");
    assert!((first.y0 - next.y0).abs() < 1.0 && next.x0 >= first.x1, "{first:?} {next:?}");
}

#[gpui::test]
fn changing_the_minimum_reflows_cells_at_the_same_width(cx: &mut TestAppContext) {
    let (grid, _, cx) = drawn(cx, by(3, 6), Ways::default(), 330.0);
    let spec = GridSpec { columns: Columns::Least(150.0), ..by(1, 6) };
    cx.update(|_, cx| grid.update(cx, |grid, cx| grid.respec(spec, cx)));
    cx.redraw();
    cx.redraw();
    assert_eq!(cx.update(|_, cx| grid.read(cx).columns), 2);
    let first = inside(cx, "第 0 张", 0.5);
    assert!(inside(cx, "第 2 张", 0.5).y > first.y);
}

#[gpui::test]
fn a_narrow_place_still_has_one_column(cx: &mut TestAppContext) {
    let (grid, _, cx) = drawn(cx, GridSpec { columns: Columns::Least(100.0), ..by(1, 3) }, Ways::default(), 60.0);
    assert_eq!(cx.update(|_, cx| grid.read(cx).columns), 1);
}

#[gpui::test]
fn only_what_can_be_seen_is_asked_for_and_drawn(cx: &mut TestAppContext) {
    let (grid, log, cx) = drawn(cx, by(4, 5000), Ways::default(), 330.0);
    let cells = cx.nodes().iter().filter(|node| node.role() == Role::GridCell).count();
    assert!(cells < 200, "{cells}");
    cx.update(|_, cx| grid.update(cx, |grid, cx| grid.show(4000, cx)));
    cx.redraw();
    let asked = log.take();
    assert!(asked.iter().any(|told| matches!(told, Told::Event(ListEvent::Need(range)) if range.contains(&4000))), "{asked:?}");
    assert!(asked.len() < 8, "{asked:?}");
}

#[gpui::test]
fn many_cells_are_picked_with_the_keyboard_and_the_mouse(cx: &mut TestAppContext) {
    let (grid, log, cx) = drawn(cx, by(3, 6), Ways { many: true, ..Ways::default() }, 330.0);
    cx.keys("space");
    assert_eq!(log.take(), [picks(&["c0"])]);
    cx.keys("shift-down");
    assert_eq!(log.take(), [picks(&["c0", "c1", "c2", "c3"])]);
    let at = inside(cx, "第 5 张", 0.5);
    let held = cx.update(|_, cx| Modifiers::secondary_key(cx));
    cx.simulate_click(at, held);
    assert_eq!(log.take(), [picks(&["c0", "c1", "c2", "c3", "c5"])]);
    cx.keys("escape");
    assert_eq!(log.take(), [picks(&[])]);
    assert!(cx.update(|_, cx| grid.read(cx).chosen().is_empty()));
}

#[gpui::test]
fn a_cell_moves_with_the_keyboard_and_only_crosses_when_allowed(cx: &mut TestAppContext) {
    let spec = GridSpec { groups: vec![group("a", 4), group("b", 2)], ..by(3, 6) };
    let (grid, log, cx) = drawn(cx, spec, Ways { sorts: true, ..Ways::default() }, 330.0);
    cx.keys("down alt-right");
    assert_eq!(log.take(), [moved("c0", "a", Some("c2"))]);
    cx.keys("alt-left alt-left alt-down");
    assert_eq!(log.take(), [moved("c0", "a", Some("c1")), moved("c0", "a", None)]);
    cx.keys("alt-right");
    assert_eq!(log.take(), []);
    cx.update(|_, cx| grid.update(cx, |grid, cx| grid.set_ways(Ways { sorts: true, crosses: true, ..Ways::default() }, cx)));
    cx.keys("alt-right");
    assert_eq!(log.take(), [moved("c0", "b", Some("c4"))]);
    assert_eq!(cx.update(|_, cx| grid.read(cx).spec.groups.iter().map(|group| group.count).collect::<Vec<_>>()), [3, 3]);
}

#[gpui::test]
fn a_cell_is_dragged_next_to_another(cx: &mut TestAppContext) {
    let (_, log, cx) = drawn(cx, by(3, 6), Ways { sorts: true, ..Ways::default() }, 330.0);
    let (from, to) = (inside(cx, "第 0 张", 0.5), inside(cx, "第 4 张", 0.8));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(from + point(px(12.0), px(4.0)), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.redraw();
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    assert_eq!(log.take(), [moved("c0", "", Some("c5"))]);
}

fn drop_files(cx: &mut VisualTestContext, from: gpui::Point<Pixels>, to: gpui::Point<Pixels>) {
    let paths = ExternalPaths(vec!["b.png".into(), "a.txt".into()].into());
    cx.simulate_event(gpui::FileDropEvent::Entered { position: from, paths });
    cx.simulate_event(gpui::FileDropEvent::Pending { position: from });
    cx.simulate_event(gpui::FileDropEvent::Submit { position: to });
}

#[gpui::test]
fn tiles_receive_files_at_submit_but_the_gap_and_unused_cells_have_no_target(cx: &mut TestAppContext) {
    let ways = Ways { takes: true, file_target_revision: Some(3), sorts: true, ..Ways::default() };
    let spec = GridSpec { look: Look::Tile, gap: Size::L, ..by(3, 2) };
    let (_, log, cx) = drawn(cx, spec, ways, 330.0);
    let from = inside(cx, "第 0 张", 0.5);
    let to = inside(cx, "第 1 张", 0.5);
    let left = inside(cx, "第 0 张", 1.0);
    let right = inside(cx, "第 1 张", 0.0);
    let gap = point((left.x + right.x) / 2.0, to.y);
    let unused = point(to.x + (to.x - from.x), to.y);
    drop_files(cx, from, to);
    let paths = vec!["b.png".into(), "a.txt".into()];
    assert_eq!(log.take(), [Told::Done(ListDone::FilesOn { id: "c1".into(), revision: 3, paths })]);
    for position in [gap, unused] {
        drop_files(cx, to, position);
        assert_eq!(log.take(), [Told::Done(ListDone::Files(vec!["b.png".into(), "a.txt".into()]))]);
    }
    cx.press(Role::GridCell, "第 0 张");
    assert_eq!(log.take(), [pressed(0)]);
}

#[gpui::test]
fn grid_drops_require_takes_and_only_opted_in_grids_name_the_cell(cx: &mut TestAppContext) {
    let ways = Ways { file_target_revision: Some(0), ..Ways::default() };
    let (grid, log, cx) = drawn(cx, by(2, 2), ways, 330.0);
    let at = inside(cx, "第 1 张", 0.5);
    drop_files(cx, at, at);
    assert!(log.take().is_empty());
    cx.update(|_, cx| grid.update(cx, |grid, cx| grid.set_ways(Ways { takes: true, ..Ways::default() }, cx)));
    cx.redraw();
    drop_files(cx, at, at);
    assert_eq!(log.take(), [Told::Done(ListDone::Files(vec!["b.png".into(), "a.txt".into()]))]);
}

#[gpui::test]
fn sorting_inside_a_file_grid_moves_the_target_with_the_cell(cx: &mut TestAppContext) {
    let ways = Ways { takes: true, file_target_revision: Some(9), sorts: true, ..Ways::default() };
    let (_, log, cx) = drawn(cx, by(3, 3), ways, 330.0);
    let from = inside(cx, "第 0 张", 0.5);
    let to = inside(cx, "第 1 张", 0.8);
    let none = Modifiers::default();
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(from + point(px(12.0), px(4.0)), MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.redraw();
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert_eq!(log.take(), [moved("c0", "", Some("c2"))]);
    let after = inside(cx, "第 0 张", 0.5);
    assert!(after.x > from.x);
    drop_files(cx, from, after);
    let paths = vec!["b.png".into(), "a.txt".into()];
    assert_eq!(log.take(), [Told::Done(ListDone::FilesOn { id: "c0".into(), revision: 9, paths })]);
}

#[gpui::test]
fn pending_cells_cannot_inherit_a_target_from_a_different_page(cx: &mut TestAppContext) {
    let ways = Ways { takes: true, file_target_revision: Some(2), ..Ways::default() };
    let spec = by(2, 2);
    let (grid, log, cx) = drawn(cx, spec.clone(), ways, 330.0);
    let at = inside(cx, "第 1 张", 0.5);
    cx.update(|_, cx| grid.update(cx, |grid, cx| grid.respec(spec, cx)));
    cx.redraw();
    log.take();
    drop_files(cx, at, at);
    assert_eq!(log.take(), [Told::Done(ListDone::Files(vec!["b.png".into(), "a.txt".into()]))]);
    cx.update(|_, cx| grid.update(cx, |grid, cx| grid.put_rows(0, numbered(8, 2), cx)));
    let new = inside(cx, "第 9 张", 0.5);
    drop_files(cx, at, new);
    let paths = vec!["b.png".into(), "a.txt".into()];
    assert_eq!(log.take(), [Told::Done(ListDone::FilesOn { id: "c9".into(), revision: 2, paths })]);
}

#[gpui::test]
fn a_group_folds_and_its_cells_are_gone(cx: &mut TestAppContext) {
    let spec = GridSpec { groups: vec![group("a", 4), group("b", 2)], ..by(3, 6) };
    let (_, log, cx) = drawn(cx, spec, Ways::default(), 330.0);
    cx.press(Role::Button, "a");
    assert_eq!(log.take(), [Told::Event(ListEvent::Fold { group: "a".into(), open: false })]);
    cx.redraw();
    assert!(cx.node(Role::GridCell, "第 0 张").is_none());
    assert!(cx.node(Role::GridCell, "第 4 张").is_some());
}

#[gpui::test]
fn holding_space_peeks_and_letting_go_ends_it(cx: &mut TestAppContext) {
    let (_, log, cx) = drawn(cx, by(3, 3), Ways { peeks: true, ..Ways::default() }, 330.0);
    let stroke = Keystroke::parse("space").expect("a key");
    cx.simulate_event(KeyDownEvent { keystroke: stroke.clone(), is_held: false, prefer_character_input: false });
    cx.wait(1_000);
    assert_eq!(log.take(), [Told::Done(ListDone::Peek { id: "c0".into(), on: true })]);
    cx.simulate_event(KeyUpEvent { keystroke: stroke });
    assert_eq!(log.take(), [Told::Done(ListDone::Peek { id: "c0".into(), on: false })]);
}

#[gpui::test]
fn nothing_says_so(cx: &mut TestAppContext) {
    let (_, _, cx) = drawn(cx, by(3, 0), Ways::default(), 330.0);
    assert!(cx.nodes().iter().any(|node| node.label().is_some_and(|label| label.contains("没有") || label.contains("还没"))), "an empty grid explains itself");
}

#[gpui::test]
fn a_tick_says_whether_it_is_on(cx: &mut TestAppContext) {
    let (_, _, cx) = drawn(cx, by(2, 2), Ways { many: true, ..Ways::default() }, 300.0);
    cx.keys("secondary-a");
    cx.redraw();
    assert_eq!(cx.need(Role::CheckBox, "第 1 张").toggled(), Some(gpui::Toggled::True));
    assert_eq!(cx.need(Role::GridCell, "第 1 张").is_selected(), Some(true));
}

#[gpui::test]
fn a_cell_is_renamed_in_its_place(cx: &mut TestAppContext) {
    let (_, log, cx) = drawn(cx, by(3, 5), Ways { renames: true, ..Ways::default() }, 600.0);
    cx.keys("right f2");
    cx.redraw();
    let there = inside(cx, "第 1 张", 0.5);
    cx.simulate_click(there, Modifiers::default());
    cx.redraw();
    assert!(log.take().iter().all(|told| *told != pressed(1)), "a click while typing does not open the cell");
    cx.keys("secondary-a");
    cx.simulate_input("新名字");
    cx.keys("enter");
    assert_eq!(log.take(), [Told::Done(ListDone::Rename { id: "c1".into(), name: "新名字".into() })]);
    cx.keys("f2");
    cx.redraw();
    cx.simulate_input("算了");
    cx.keys("escape");
    cx.redraw();
    assert!(log.take().is_empty());
    assert!(cx.node(Role::TextInput, "改名 第 1 张").is_none());
    cx.keys("enter");
    assert_eq!(log.take(), [pressed(1)], "the keys are back on the grid");
}

#[gpui::test]
fn a_menu_stays_inside_a_low_stage(cx: &mut TestAppContext) {
    let made = Rc::new(RefCell::new(None));
    let kept = Rc::clone(&made);
    let cx = show(cx, move |_, cx| {
        let grid = kept.borrow_mut().get_or_insert_with(|| cx.new(|cx| Grid::new(by(2, 4), cx))).clone();
        div().w_full().h(px(260.0)).child(crate::stage(crate::Theme::of(cx), div().size_full().child(grid)))
    });
    let grid: Entity<Grid> = made.borrow().clone().expect("the grid was drawn");
    cx.update(|_, cx| {
        grid.update(cx, |grid, cx| {
            let items = || (0..7).map(|at| crate::context_menu::MenuItem::new(format!("{at}"), format!("第 {at} 项"))).collect();
            let menu: crate::list::RowMenu = Rc::new(move |_, _, _| crate::context_menu::MenuSpec::new("条目", vec![crate::context_menu::MenuGroup::new(items())]));
            grid.set_ways(Ways { menu: Some(menu), ..Ways::default() }, cx);
            grid.put_rows(0, numbered(0, 4), cx);
        });
    });
    cx.redraw();
    let at = inside(cx, "第 0 张", 0.5);
    let at = point(at.x, px(120.0));
    cx.update(|window, cx| grid.update(cx, |grid, cx| grid.open_menu_at(0, at, window, cx)));
    cx.redraw();
    let menu = cx.need(Role::Menu, "条目").bounds().expect("it has a place");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    assert!(menu.y0 >= 0.0 && menu.y1 / scale <= 252.0, "{menu:?} at {scale}");
}

fn give(grid: &Entity<Grid>, groups: Vec<Group>, cells: &[usize], cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        grid.update(cx, |grid, cx| {
            grid.respec(GridSpec { groups, ..by(3, cells.len()) }, cx);
            grid.put_rows(0, cells.iter().flat_map(|at| numbered(*at, 1)).collect(), cx);
        });
    });
    cx.redraw();
}

fn dragging(from: gpui::Point<Pixels>, to: gpui::Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(from + point(px(12.0), px(4.0)), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
}

#[gpui::test]
fn a_cell_dropped_where_its_group_just_went_away_stays(cx: &mut TestAppContext) {
    let spec = GridSpec { groups: vec![group("a", 3), group("b", 3)], ..by(3, 6) };
    let (grid, log, cx) = drawn(cx, spec, Ways { sorts: true, crosses: true, ..Ways::default() }, 330.0);
    let (from, to) = (inside(cx, "第 0 张", 0.5), inside(cx, "第 5 张", 0.8));
    dragging(from, to, cx);
    give(&grid, vec![group("a", 3)], &[0, 1, 2], cx);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    assert_eq!(log.take(), [moved("c0", "a", None)]);
}

#[gpui::test]
fn the_cell_that_was_taken_is_the_one_that_moves(cx: &mut TestAppContext) {
    let (grid, log, cx) = drawn(cx, by(3, 5), Ways { sorts: true, ..Ways::default() }, 330.0);
    let (from, to) = (inside(cx, "第 2 张", 0.5), inside(cx, "第 0 张", 0.1));
    dragging(from, to, cx);
    give(&grid, Vec::new(), &[9, 0, 1, 2, 3, 4], cx);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    assert_eq!(log.take(), [moved("c2", "", Some("c9"))]);
}

#[gpui::test]
fn shift_and_the_cursor_follow_the_cell_not_its_place(cx: &mut TestAppContext) {
    let (grid, log, cx) = drawn(cx, by(3, 8), Ways { many: true, ..Ways::default() }, 330.0);
    cx.keys("right right right shift-right");
    assert_eq!(log.take(), [picks(&["c3", "c4"])]);
    give(&grid, Vec::new(), &[9, 0, 1, 2, 3, 4, 5, 6, 7], cx);
    log.take();
    cx.keys("shift-right");
    assert_eq!(log.take(), [picks(&["c3", "c4", "c5"])]);
    cx.keys("enter");
    assert_eq!(log.take(), [Told::Event(ListEvent::Press { id: "c5".into(), at: 6 })]);
}

#[gpui::test]
fn a_reader_press_on_a_tick_not_yet_shown_ticks_it(cx: &mut TestAppContext) {
    let (_, log, cx) = drawn(cx, by(2, 4), Ways { many: true, ..Ways::default() }, 320.0);
    cx.reader_press(Role::CheckBox, "第 2 张");
    assert_eq!(log.take(), [picks(&["c2"])]);
}

#[gpui::test]
fn renaming_keeps_edits_on_switch_and_returns_focus_after_blur_click(cx: &mut TestAppContext) {
    let (grid, log, cx) = drawn(cx, by(3, 5), Ways { renames: true, ..Ways::default() }, 330.0);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.keys("f2");
    cx.redraw();
    cx.simulate_input("甲改");
    cx.update(|window, cx| grid.update(cx, |grid, cx| grid.rename(&"c1".into(), window, cx)));
    cx.redraw();
    assert_eq!(log.take(), [Told::Done(ListDone::Rename { id: "c0".into(), name: "甲改".into() })]);
    cx.simulate_input("乙改");
    let other = inside(cx, "第 2 张", 0.5);
    cx.simulate_click(other, Modifiers::default());
    cx.redraw();
    assert_eq!(log.take(), [Told::Done(ListDone::Rename { id: "c1".into(), name: "乙改".into() }), pressed(2)]);
    assert!(cx.update(|window, cx| grid.focus_handle(cx).is_focused(window)));
    cx.keys("enter");
    assert_eq!(log.take(), [pressed(2)]);
}
