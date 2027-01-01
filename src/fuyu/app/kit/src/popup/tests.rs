use gpui::{AppContext, Bounds, Entity, ParentElement, Role, Styled, TestAppContext, VisualTestContext, accesskit::Node, div, px, size};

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

#[test]
fn what_opens_stays_where_it_was_opened_unless_the_area_ends() {
    let bounds = |x: f32, y: f32, w: f32, h: f32| Bounds::new(gpui::point(px(x), px(y)), gpui::size(px(w), px(h)));
    let area = bounds(100.0, 0.0, 400.0, 300.0);
    let size = gpui::size(px(120.0), px(150.0));
    let at = |target, below| super::within::place(target, area, below, size);
    assert_eq!(at(bounds(110.0, 20.0, 40.0, 20.0), true), gpui::point(px(110.0), px(44.0)));
    assert_eq!(at(bounds(110.0, 200.0, 40.0, 20.0), false), gpui::point(px(110.0), px(46.0)));
    assert_eq!(at(bounds(450.0, 200.0, 0.0, 0.0), true), gpui::point(px(372.0), px(142.0)), "past the right and the bottom");
    assert_eq!(at(bounds(90.0, 100.0, 40.0, 20.0), false), gpui::point(px(108.0), px(8.0)), "past the left and the top");
}

#[gpui::test]
fn an_oversized_popup_fits_inside_a_narrow_stage(cx: &mut TestAppContext) {
    let cx = show(cx, |window, cx| {
        let target = Bounds::new(gpui::point(px(30.0), px(10.0)), size(px(600.0), px(20.0)));
        let body = div().w_full().h(px(300.0));
        div().child(super::popup(&crate::Theme::of(cx), target, 600.0, body, window, cx))
    });
    cx.simulate_resize(size(px(150.0), px(90.0)));
    cx.redraw();
    cx.update(|window, cx| {
        let quad = window.painted_quads().into_iter().find(|quad| quad.border_color == crate::Theme::of(cx).colors.line_strong).expect("a popup");
        let bounds = quad.bounds;
        let scale = window.scale_factor();
        assert!(bounds.left().0 >= 0.0 && bounds.right().0 <= 150.0 * scale && bounds.size.width.0 > 0.0, "{bounds:?}");
        assert!(bounds.top().0 >= 0.0 && bounds.bottom().0 <= 90.0 * scale && bounds.size.height.0 > 0.0, "{bounds:?}");
    });
}

#[gpui::test]
fn a_popup_over_glass_hides_what_is_written_under_it(cx: &mut TestAppContext) {
    for glass in [false, true] {
        let cx = show(cx, move |_, cx| {
            let target = Bounds::new(gpui::point(px(30.0), px(10.0)), size(px(60.0), px(20.0)));
            crate::theme::scope(crate::Theme::of(cx), Popped(target)).glass(glass)
        });
        cx.redraw();
        cx.update(|window, cx| {
            let colors = crate::Theme::of(cx).colors;
            let covered = window.painted_quads().into_iter().any(|quad| quad.background == colors.popup.into());
            assert!(covered, "{glass}");
            let framed = window.painted_quads().into_iter().any(|quad| quad.border_color == colors.line_strong);
            assert_eq!(framed, !glass, "{glass}");
        });
    }
}

#[derive(gpui::IntoElement)]
struct Popped(Bounds<gpui::Pixels>);

impl gpui::RenderOnce for Popped {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl gpui::IntoElement {
        div().child(super::popup(&crate::Theme::of(cx), self.0, 200.0, div().h(px(40.0)), window, cx))
    }
}
