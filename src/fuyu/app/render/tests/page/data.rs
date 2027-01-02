use fuyu_view::{
    ChartKind, Columns, Control, Field, List, Node, Playhead, Section, Selection, Sound, TableCell, TimedLine, button, calendar, chart,
    column, form, moment, preview, row_item, series, table, table_column, table_row, text, timed_line, timed_text, timeline, waveform,
};
use gpui::{FileDropEvent, Role, TestAppContext, point, px};
use serde_json::json;

use crate::support::{Seen, act, set, show};

fn cells(count: usize) -> Vec<fuyu_view::Row> {
    (0..count).map(|at| row_item(format!("p{at}"), format!("图 {at}")).on("open")).collect()
}

fn of_row(action: &str, list: &str, row: &str) -> serde_json::Value {
    json!({ "action": format!("\"{action}\""), "list": list, "row": row })
}

#[gpui::test]
fn a_grid_draws_cells_asks_for_rows_and_hands_back_presses(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, column([List::of("g", cells(4)).grid(Columns::Least(100.0))]));
    assert!(page.read_with(cx, |page, _| page.grid("g").is_some() && page.list("g").is_none()));
    cx.press(Role::GridCell, "图 1");
    assert_eq!(told.take(), [of_row("open", "g", "p1")]);

    set(&page, cx, column([fuyu_view::list("g", 8).grid(Columns::Count(2))]));
    let asked = told.take();
    assert!(asked.iter().any(|one| one["rows"] == "g"), "{asked:?}");
    cx.update(|window, cx| page.update(cx, |page, cx| page.put_rows("g", 0, cells(8), window, cx)));
    cx.press(Role::GridCell, "图 6");
    assert_eq!(told.take(), [of_row("open", "g", "p6")]);

    set(&page, cx, column([List::of("g", cells(2))]));
    assert!(page.read_with(cx, |page, _| page.grid("g").is_none() && page.list("g").is_some()));
}

#[gpui::test]
fn a_row_moves_to_another_group_and_files_are_taken(cx: &mut TestAppContext) {
    let tree = column([List::of("l", [row_item("a", "甲"), row_item("b", "乙")])
        .group("one", "一", 1)
        .group("two", "二", 1)
        .crosses("moved")
        .takes("files")]);
    let (_, told, cx) = show(cx, tree);
    cx.keys("tab down alt-down");
    let moved = told.take();
    assert_eq!(moved.len(), 1, "{moved:?}");
    assert_eq!((&moved[0]["row"], &moved[0]["value"]["group"]), (&json!("a"), &json!("two")));

    let (at, file) = (point(px(40.0), px(40.0)), std::path::PathBuf::from("a.png"));
    cx.simulate_event(FileDropEvent::Entered { position: at, paths: gpui::ExternalPaths(vec![file].into()) });
    cx.simulate_event(FileDropEvent::Pending { position: at });
    cx.simulate_event(FileDropEvent::Submit { position: at });
    cx.run_until_parked();
    assert_eq!(told.take(), [json!({ "action": "\"files\"", "list": "l", "value": ["a.png"] })]);
}

fn usage(rows: &[(&str, f64)]) -> Node {
    let rows = rows.iter().map(|(name, used)| {
        table_row(*name, [TableCell::from(*name), TableCell::number(format!("{used} MB"), *used), TableCell::default().node(button(format!("停 {name}")).on("stop"))]).on("open")
    });
    column([table("t", [table_column("name", "名字").sorts(), table_column("used", "占用").end().sorts(), table_column("act", "操作")])
        .rows(rows)
        .picks("picked")
        .on_sort("sorted")])
    .into()
}

#[gpui::test]
fn a_table_sorts_presses_rows_and_keeps_the_users_order(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, usage(&[("甲", 1.0), ("乙", 3.0)]));
    cx.press(Role::Button, "停 乙");
    assert_eq!(told.take(), [of_row("stop", "t", "乙")]);
    cx.press(Role::Cell, "甲");
    assert_eq!(told.take(), [json!({ "action": "\"picked\"", "list": "t", "value": ["甲"] }), of_row("open", "t", "甲")]);
    cx.press(Role::ColumnHeader, "占用");
    assert_eq!(told.take(), [json!({ "action": "\"sorted\"", "list": "t", "value": { "column": "used", "down": true } })]);

    set(&page, cx, usage(&[("甲", 1.0), ("乙", 3.0), ("丙", 2.0)]));
    let top = |cx: &mut gpui::VisualTestContext, name: &str| cx.need(Role::Cell, name).bounds().expect("drawn").y0;
    assert!(top(cx, "乙") < top(cx, "丙") && top(cx, "丙") < top(cx, "甲"));
}

#[gpui::test]
fn a_timeline_hands_back_presses_and_its_buttons(cx: &mut TestAppContext) {
    let made = timeline("day", [moment("m", 1_800_000_000_000, "开会").on("open").button(button("完成").on("done")).meta(text("三楼"))]).hide_now();
    let (_, told, cx) = show(cx, column([made]));
    cx.press(Role::Button, "完成");
    assert_eq!(told.take(), [of_row("done", "day", "m")]);
    cx.press(Role::Label, "开会");
    assert_eq!(told.take(), [of_row("open", "day", "m")]);
}

#[gpui::test]
fn a_calendar_hands_back_days_and_months(cx: &mut TestAppContext) {
    let made = calendar("日程").selected("2026-12-24").today("2026-12-24").on_pick("day").on_turn("month");
    let (_, told, cx) = show(cx, column([made]));
    cx.press(Role::GridCell, "12月9日 星期三");
    assert_eq!(told.take(), [act("day", "2026-12-09")]);
    cx.press(Role::Button, "下个月");
    assert_eq!(told.take(), [act("month", "2027-01")]);
}

#[gpui::test]
fn a_chart_is_read_and_a_point_picked(cx: &mut TestAppContext) {
    let made = chart("占用", ChartKind::Bars).series(series("CPU", [10.0, 45.0, 30.0])).labels(["一", "二", "三"]).unit("%").on_pick("point");
    let (_, told, cx) = show(cx, column([made]));
    assert!(cx.nodes().iter().any(|node| node.role() == Role::Image && node.label().is_some_and(|label| label.starts_with("占用"))));
    cx.keys("tab home right enter");
    assert_eq!(told.take(), [act("point", 1)]);
}

#[gpui::test]
fn a_waveform_draws_levels_and_listens_on_its_channel(cx: &mut TestAppContext) {
    let tree = column([waveform("录音", Sound::Levels(vec![0.2, 0.9])), waveform("麦克风", Sound::Live("mic".into()))]);
    let (page, _, cx) = show(cx, tree);
    cx.need(Role::Image, "录音");
    cx.need(Role::Image, "麦克风");
    assert_eq!(page.read_with(cx, |page, _| page.channels()), ["mic"]);
}

fn words() -> [TimedLine; 2] {
    [timed_line(0, "第一句"), timed_line(10_000, "第二句")]
}

#[gpui::test]
fn timed_words_follow_a_walking_position_and_a_line_can_be_picked(cx: &mut TestAppContext) {
    let now = cx.executor().utc_now().duration_since(std::time::UNIX_EPOCH).expect("after 1970").as_millis() as u64;
    let walking = timed_text("歌词", words(), Playhead::walking(9_000, now, 1.0)).rows(3).on_now("now").on_pick("seek");
    let (page, told, cx) = show(cx, column([walking.clone()]));
    assert_eq!(told.take(), [act("now", json!({ "line": 0 }))]);
    cx.wait(1_100);
    cx.redraw();
    cx.run_until_parked();
    assert_eq!(told.take(), [act("now", json!({ "line": 1 }))]);
    cx.press(Role::Button, "第一句");
    assert_eq!(told.take(), [act("seek", 0)]);

    let mut held = walking;
    held.playhead = Playhead::At(0);
    set(&page, cx, column([held]));
    assert_eq!(told.take(), [act("now", json!({ "line": 0 }))]);
}

#[gpui::test]
fn a_preview_is_one_picture_and_nothing_inside_answers(cx: &mut TestAppContext) {
    let inside = column([Node::from(button("开始").on("go")), timed_text("歌词", words(), Playhead::At(0)).on_now("now").into()]);
    let (_, told, cx) = show(cx, column([preview("岛的样子", 320, 120, inside)]));
    cx.need(Role::Image, "岛的样子");
    cx.press(Role::Image, "岛的样子");
    assert!(told.take().is_empty());
}

fn settings() -> Node {
    let rows = vec![
        Field::new("token", "令牌", Control::secret(false, "粘贴令牌".into())),
        Field::new("days", "哪几天", Control::weekdays(vec![1])),
        Field::new("folder", "存到", Control::path(String::new(), true)),
        Field::new("color", "颜色", Control::color(String::new())),
        Field::new("date", "日期", Control::date("2026-12-24".into())),
        Field::new("at", "时间", Control::time("09:30".into())),
        Field::new("parts", "显示", Control::switches(vec![fuyu_view::Opt::new("a", "天气"), fuyu_view::Opt::new("b", "日程")], vec!["a".into()], 0)),
    ];
    column([form([Section::new(rows).with_title("设置".into()).with_hint(String::new())]).on("set")]).into()
}

fn row_value(row: &str, value: serde_json::Value) -> serde_json::Value {
    json!({ "action": "\"set\"", "row": row, "value": value })
}

#[gpui::test]
fn the_new_form_rows_hand_back_their_values(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, settings());
    cx.press(Role::CheckBox, "周三");
    assert_eq!(told.take(), [row_value("days", json!([1, 3]))]);
    cx.press(Role::Switch, "日程");
    assert_eq!(told.take(), [row_value("parts", json!(["a", "b"]))]);
    cx.press(Role::PasswordInput, "令牌");
    cx.simulate_input("abc");
    cx.keys("enter");
    assert_eq!(told.take(), [row_value("token", json!("abc"))]);
    cx.press(Role::Button, "选择… 存到");
    assert!(cx.cx.did_prompt_for_paths());
    cx.cx.simulate_path_prompt_response(|_| Some(vec![std::path::PathBuf::from("out")]));
    cx.run_until_parked();
    assert_eq!(told.take(), [row_value("folder", json!("out"))]);
}

#[gpui::test]
fn selection_of_a_grid_hands_back_the_ids(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, column([List::of("g", cells(3)).grid(Columns::Count(3)).selection(Selection::Single, "one")]));
    cx.press(Role::GridCell, "图 2");
    assert_eq!(told.take(), [json!({ "action": "\"one\"", "list": "g", "value": ["p2"] }), of_row("open", "g", "p2")]);
}

#[gpui::test]
fn an_empty_table_draws_embedded_forms_and_popovers(cx: &mut TestAppContext) {
    let fields = form([Section::new(vec![Field::new("auto", "自动刷新", Control::Toggle(false))])]).on("changed");
    let pop = fuyu_view::popover("帮助", button("查看帮助"), button("导入").on("import"));
    let empty_table = table("empty", [table_column("name", "名字")]).empty(column([Node::from(fields), pop.into()]));
    let (_, told, cx) = show(cx, column([empty_table]));
    cx.press(Role::Switch, "自动刷新");
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "auto", "value": true })]);
    cx.press(Role::Button, "查看帮助");
    cx.press(Role::Button, "导入");
    assert_eq!(told.take(), [json!({ "action": "\"import\"" })]);
}

#[gpui::test]
fn switching_columns_on_a_same_id_table_cancels_pending_width_events_and_resets_manual_widths(cx: &mut TestAppContext) {
    use app_kit::table::TableEvent;
    use std::collections::HashMap;

    let tab_a = table("main", [table_column("name", "名字"), table_column("used", "占用")])
        .rows([table_row("a", [TableCell::from("甲"), TableCell::from("1 MB")])])
        .on_width("width_a");
    let tab_b = table("main", [table_column("name", "名字"), table_column("extra", "备注")])
        .rows([table_row("b", [TableCell::from("乙"), TableCell::from("新")])])
        .on_width("width_b");

    let (page, told, cx) = show(cx, column([tab_a]));
    let col_width = |cx: &mut gpui::VisualTestContext| {
        let bounds = cx.need(Role::ColumnHeader, "名字").bounds().expect("header bounds");
        let scale = cx.update(|window, _| f64::from(window.scale_factor()));
        (bounds.x1 - bounds.x0) / scale
    };
    let initial = col_width(cx);
    cx.update(|_, cx| {
        let entity = page.read(cx).table("main").expect("table kept");
        entity.update(cx, |table, cx| {
            table.set_widths(HashMap::from([("name".into(), 300.0)]), cx);
            cx.emit(TableEvent::Width { column: "name".into(), wide: Some(300.0) });
        });
    });
    cx.run_until_parked();
    let widened = col_width(cx);
    assert!(widened > initial + 40.0, "initial={initial}, widened={widened}");

    set(&page, cx, column([tab_b]));
    cx.wait(500);
    assert!(told.take().is_empty());
    let after = col_width(cx);
    assert!((after - initial).abs() < 10.0, "initial={initial}, after={after}");
}
