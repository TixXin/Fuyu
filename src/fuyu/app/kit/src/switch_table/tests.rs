use super::*;
use crate::words::Lang;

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
