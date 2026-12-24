use gpui::{AppContext, Entity, ParentElement, Role, Styled, TestAppContext, VisualTestContext, accesskit::Node, div, px, size};

use crate::{
    grid::{Columns, Grid, GridSpec},
    list::Row,
    table::{Cell, Column, Line, Table, TableSpec, Width},
    tabs::{Tab, Tabs},
    testing::{Seen, show},
};

fn places(nodes: &[Node]) -> Vec<String> {
    nodes.iter().map(|node| format!("{:?} {:?} {:?}", node.role(), node.label(), node.bounds())).collect()
}

fn squeeze(cx: &mut VisualTestContext) {
    cx.redraw();
    cx.redraw();
    let wide = places(&cx.drawn());
    cx.simulate_resize(size(px(150.0), px(400.0)));
    cx.run_until_parked();
    let alone = places(&cx.drawn());
    cx.redraw();
    let after = places(&cx.nodes());
    assert_ne!(wide, after);
    assert_eq!(alone, after);
}

#[gpui::test]
fn tabs_fold_as_soon_as_the_window_is_narrow(cx: &mut TestAppContext) {
    let names = ["倒计时", "秒表", "世界时钟", "番茄钟"];
    let cx = show(cx, move |_, _| div().w_full().child(Tabs::new("tabs", "计时", names.map(|name| Tab::new(name, name)), names[0])));
    assert!(cx.node(Role::ComboBox, "更多").is_none());
    squeeze(cx);
    cx.need(Role::ComboBox, "更多");
}

#[gpui::test]
fn a_table_fits_its_columns_as_soon_as_the_window_is_narrow(cx: &mut TestAppContext) {
    let kept: std::cell::OnceCell<Entity<Table>> = std::cell::OnceCell::new();
    let spec = TableSpec {
        name: "程序".into(),
        columns: vec![Column::new("name", "程序").least(40.0), Column::new("note", "备注").width(Width::Share(2.0))],
        lines: vec![Line { id: "a".into(), cells: vec![Cell::words("甲"), Cell::words("乙")], presses: false }],
        ..TableSpec::default()
    };
    let cx = show(cx, move |_, cx| div().w_full().h(px(300.0)).child(kept.get_or_init(|| cx.new(|cx| Table::new(spec.clone(), cx))).clone()));
    squeeze(cx);
}

#[gpui::test]
fn a_grid_changes_its_columns_as_soon_as_the_window_is_narrow(cx: &mut TestAppContext) {
    let kept: std::cell::OnceCell<Entity<Grid>> = std::cell::OnceCell::new();
    let spec = GridSpec { name: "截图".into(), total: 4, columns: Columns::Least(60.0), ..GridSpec::default() };
    let cx = show(cx, move |_, cx| {
        let grid = kept.get_or_init(|| {
            let grid = cx.new(|cx| Grid::new(spec.clone(), cx));
            let rows = (0..4).map(|at| Row::new(format!("c{at}"), format!("第 {at} 张"))).collect();
            grid.update(cx, |grid, cx| grid.put_rows(0, rows, cx));
            grid
        });
        div().w_full().h(px(300.0)).child(grid.clone())
    });
    cx.need(Role::GridCell, "第 3 张");
    squeeze(cx);
}
