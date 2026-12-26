use app_kit::{Amount, Size, Tone, icon::Icon, input::draw, progress::Progress, table::{Cell, Column, Line, Side, Sort, Table, TableSpec, Width}, text::Text};
use gpui::{App, AppContext, IntoElement, ParentElement, Styled, Window, div, px};

use super::{State, say, state};

fn program(at: usize, cx: &App) -> Line {
    let programs = [("Chrome", 12.4, 2310.0), ("rust-analyzer", 38.0, 4120.0), ("浮屿 / Fuyu", 0.3, 86.0), ("Visual Studio Code — fuyu-next workspace", 4.6, 1540.0), ("WeChat", 1.1, 640.0)];
    let (name, cpu, memory) = programs[at % programs.len()];
    let share = cpu / 40.0;
    let words = say(cx, "处理器占用", "CPU use");
    let name_cell = Cell::draw(
        name,
        draw(move |_, _| div().min_w_0().flex().items_center().gap(px(8.0)).child(Icon::new("app-window").paint(Tone::Dim)).child(div().min_w_0().child(Text::plain("name", name).lines(1))).into_any_element()),
    );
    let bar = Cell::draw(format!("{cpu:.0}%"), draw(move |_, _| div().w_full().child(Progress::new("p", words.clone(), Amount::Value(share)).size(Size::Xs)).into_any_element()));
    Line { id: format!("program-{at}").into(), cells: vec![name_cell, Cell::number(format!("{cpu:.1}%"), cpu), bar, Cell::number(format!("{memory:.0} MB"), memory)], presses: true }
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let columns = vec![
        Column::new("name", say(cx, "程序", "Program")).width(Width::Share(2.0)).least(120.0).sorts(),
        Column::new("cpu", say(cx, "处理器", "CPU")).side(Side::End).width(Width::Fixed(84.0)).sorts(),
        Column::new("bar", "").width(Width::Share(1.0)).least(60.0),
        Column::new("memory", say(cx, "内存", "Memory")).side(Side::End).width(Width::Fixed(92.0)).sorts(),
    ];
    let lines = (0..5).map(|at| program(at, cx)).collect();
    let total = vec![Cell::words(say(cx, "合计", "Total")), Cell::words("56.4%"), Cell::default(), Cell::words("8696 MB")];
    let programs = cx.new(|cx| Table::new(TableSpec { name: say(cx, "程序排行", "Programs"), columns: columns.clone(), lines, total, sort: Some(Sort { column: "cpu".into(), down: true }), picks: true, tallest: Some(260.0), ..TableSpec::default() }, cx));
    programs.update(cx, |table, cx| table.pick(Some("program-0".into()), cx));
    let days = ["一", "二", "三", "四", "五", "六", "日"];
    let short = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let mut wide = vec![Column::new("model", say(cx, "模型", "Model")).least(110.0)];
    wide.extend((0..7).map(|at| Column::new(format!("d{at}"), say(cx, days[at], short[at])).side(Side::End).least(70.0)));
    let spent = |model: &'static str, tone: Tone| Line { id: model.into(), cells: std::iter::once(Cell::words(model)).chain((0..7).map(|at| Cell::number(format!("${}.{at}0", at * 3 + 1), at as f64).tone(if at == 6 { tone } else { Tone::Plain }))).collect(), presses: false };
    let spend = cx.new(|cx| Table::new(TableSpec { name: say(cx, "这周的花费", "Spend this week"), columns: wide, lines: vec![spent("Opus", Tone::Danger), spent("Sonnet", Tone::Good)], tallest: Some(160.0), ..TableSpec::default() }, cx));
    let none = cx.new(|cx| Table::new(TableSpec { name: say(cx, "空的", "Empty"), columns, tallest: Some(160.0), ..TableSpec::default() }, cx));
    vec![state("sorted, picked, a total", move |_, _| programs.clone()), state("wider than its place", move |_, _| spend.clone()), state("nothing", move |_, _| none.clone())]
}
