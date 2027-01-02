use gpui::TestAppContext;

use super::*;
use crate::{testing::{Seen, show}, theme::Spec, words::Lang};

fn spec() -> SwitchTableSpec {
    let ways = vec![Way::new("bar", "收起的岛", "rectangle-horizontal"), Way::new("pages", "展开的页面", "app-window"), Way::new("desk", "桌面组件", "layout-grid")];
    let rows = vec![
        SwitchRow::new("timer", "计时器").opens(true).cell(vec![Switch::new("timer#left", "还剩多久", true)]).cell(Vec::new()).cell(vec![Switch::new("timer#one", "倒计时", false), Switch::new("timer#two", "番茄钟", true), Switch::new("timer#three", "世界时钟", false)]),
        SwitchRow::new("music", "音乐").cell(Vec::new()).cell(vec![Switch::new("music#main", "正在播放", false)]).cell(Vec::new()),
        SwitchRow::new("notes", "便笺").opens(true).cell(vec![Switch::new("notes#bar", "便笺", false).blocked("放满了")]).cell(Vec::new()).cell(vec![Switch::new("notes#desk", "便笺", true)]),
    ];
    SwitchTableSpec { name: "界面布局".into(), head: "插件".into(), ways, rows, on: "已显示".into(), off: "没显示".into(), none: "没有这种内容".into(), ..SwitchTableSpec::default() }
}

#[test]
fn a_cell_reads_its_row_its_column_and_whether_it_shows() {
    let spec = spec();
    assert_eq!(said(&spec, &spec.rows[0], 0, Lang::Zh), "计时器，收起的岛，已显示");
    assert_eq!(said(&spec, &spec.rows[0], 1, Lang::Zh), "计时器，展开的页面，没有这种内容");
    assert_eq!(said(&spec, &spec.rows[0], 2, Lang::Zh), "计时器，桌面组件，3 个里开了 1 个");
    assert_eq!(said(&spec, &spec.rows[1], 1, Lang::En), "音乐, 展开的页面, 没显示");
    assert_eq!(counted(spec.rows[0].switches(2)), (1, 3));
}

#[test]
fn only_names_that_open_and_filled_cells_take_focus() {
    let spec = spec();
    assert_eq!(spec.rows[0].spots(3), [0, 1, 3]);
    assert_eq!(spec.rows[1].spots(3), [2]);
    assert_eq!(spec.rows[2].spots(3), [0, 1, 3]);
    assert_eq!(first(&spec.rows, 3), Some((0, 0)));
    assert_eq!(first(&[], 3), None);
    assert!(spec.rows[2].switches(0)[0].is_blocked());
}

#[test]
fn arrows_walk_across_and_down_to_the_nearest_cell_that_takes_focus() {
    let rows = spec().rows;
    assert_eq!(step(&rows, 3, (0, 0), "right"), Some((0, 1)));
    assert_eq!(step(&rows, 3, (0, 1), "right"), Some((0, 3)));
    assert_eq!(step(&rows, 3, (0, 3), "right"), None);
    assert_eq!(step(&rows, 3, (0, 3), "home"), Some((0, 0)));
    assert_eq!(step(&rows, 3, (0, 0), "end"), Some((0, 3)));
    assert_eq!(step(&rows, 3, (0, 1), "down"), Some((1, 2)));
    assert_eq!(step(&rows, 3, (1, 2), "down"), Some((2, 1)));
    assert_eq!(step(&rows, 3, (2, 3), "up"), Some((1, 2)));
    assert_eq!(step(&rows, 3, (0, 3), "up"), None);
    assert_eq!(step(&rows, 3, (0, 0), "pagedown"), Some((2, 0)));
    assert_eq!(step(&rows, 3, (2, 3), "pageup"), Some((0, 3)));
    assert_eq!(step(&rows, 3, (1, 0), "down"), None);
    assert_eq!(step(&rows, 3, (0, 0), "x"), None);
}

#[gpui::test]
fn a_long_table_draws_what_is_in_sight_and_keys_still_reach_the_end(cx: &mut TestAppContext) {
    let made = Rc::new(RefCell::new(None));
    let kept = Rc::clone(&made);
    let cx = show(cx, move |_, cx| {
        let table = kept.borrow_mut().get_or_insert_with(|| cx.new(|cx| {
            let rows = (0..500).map(|at| SwitchRow::new(format!("row-{at}"), format!("Row {at}")).opens(true).cell(vec![Switch::new("one", "One", false)])).collect();
            SwitchTable::new(SwitchTableSpec { ways: vec![Way::new("bar", "Bar", "app-window")], rows, ..SwitchTableSpec::default() }, cx)
        })).clone();
        div().size_full().child(table)
    });
    cx.redraw();
    let table: Entity<SwitchTable> = made.borrow().clone().expect("the table was drawn");
    let rows = |cx: &mut gpui::VisualTestContext| -> Vec<usize> {
        cx.nodes().iter().filter(|node| node.role() == Role::Row).filter_map(|node| node.position_in_set()).collect()
    };
    let first = rows(cx);
    assert!(first.contains(&0) && first.len() < 30, "{first:?}");
    cx.update(|window, cx| table.update(cx, |table, cx| table.focus_first(window, cx)));
    for _ in 0..60 {
        cx.keys("pagedown");
    }
    let last = rows(cx);
    assert!(last.contains(&499) && !last.contains(&1) && last.len() < 30, "{last:?}");
    let (at, is_focused) = cx.update(|window, cx| {
        let table = table.read(cx);
        (table.index(), table.at.as_ref().and_then(|spot| table.handles.get(spot)).is_some_and(|handle| handle.is_focused(window) && handle.is_rendered(window)))
    });
    assert_eq!((at, is_focused), (Some((499, 0)), true));
}

#[gpui::test]
fn larger_text_widens_the_column_heads(cx: &mut TestAppContext) {
    let made = RefCell::new(None);
    let cx = show(cx, move |_, cx| {
        let table = made.borrow_mut().get_or_insert_with(|| cx.new(|cx| SwitchTable::new(spec(), cx))).clone();
        div().size_full().child(table)
    });
    cx.update(|_, cx| Theme::new(&Spec { font_scale: 1.25, ..Spec::default() }).install(cx));
    cx.simulate_resize(gpui::size(px(900.0), px(400.0)));
    cx.redraw();
    let head = cx.need(Role::ColumnHeader, "收起的岛").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let wide = (head.x1 - head.x0) / scale;
    assert!((wide - 130.0).abs() < 1.0, "{wide}");
}

#[gpui::test]
fn enter_and_space_toggle_a_switch_cell_once(cx: &mut TestAppContext) {
    use crate::testing::Log;
    let turned = Log::default();
    let heard = turned.clone();
    let made = Rc::new(RefCell::new(None));
    let kept = Rc::clone(&made);
    let cx = show(cx, move |_, cx| {
        let heard = heard.clone();
        let table = kept.borrow_mut().get_or_insert_with(|| {
            let table = cx.new(|cx| SwitchTable::new(spec(), cx));
            cx.subscribe(&table, move |_, event: &SwitchEvent, _| {
                if let SwitchEvent::Turn { on, .. } = event {
                    heard.add(*on);
                }
            }).detach();
            table
        }).clone();
        div().size_full().child(table)
    });
    cx.simulate_resize(gpui::size(px(900.0), px(400.0)));
    cx.redraw();
    let table: Entity<SwitchTable> = made.borrow().clone().expect("the table was drawn");
    cx.update(|window, cx| table.update(cx, |table, cx| table.focus_first(window, cx)));
    cx.keys("right enter");
    assert_eq!(turned.take(), [false]);
    cx.keys("space");
    assert_eq!(turned.take(), [true]);
}
