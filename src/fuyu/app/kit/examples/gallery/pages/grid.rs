use app_kit::{Radius, Size, Tone, grid::{Columns, Grid, GridSpec, Look}, icon::Icon, image::{Image, Source}, input::draw, list::{Group, Row, Ways}, text::{Span, Text}, time_text::{Clock, TimeText}};
use gpui::{App, AppContext, IntoElement, ParentElement, Styled, Window, div, px};

use super::{State, now, say, state};

fn shot(at: usize, start: u64, cx: &App) -> Row {
    let names = [("设置窗口", "Settings window"), ("报错的那一页，名字很长也只占一行", "The page with the error, one line however long"), ("会议白板", "Whiteboard"), ("地图", "Map")];
    let (zh, en) = names[at % names.len()];
    let name = say(cx, zh, en);
    let words = name.clone();
    Row {
        id: format!("shot-{at}").into(),
        lead: Some(draw(move |_, _| Image::new("picture", Source::Key("desk".into()), words.clone()).ratio(1.6).radius(Radius::Small).into_any_element())),
        title: vec![Span::new(name)],
        meta: vec![draw(move |_, _| TimeText::new("when", Clock::Ago(start.saturating_sub(at as u64 * 4_100_000))).into_any_element())],
        presses: true,
        ..Row::default()
    }
}

fn app(at: usize, cx: &App) -> Row {
    let apps = [("terminal", "终端", "Terminal"), ("folder", "文件资源管理器", "File Explorer"), ("calculator", "计算器", "Calculator"), ("palette", "画图", "Paint"), ("music", "音乐", "Music"), ("mail", "邮件", "Mail")];
    let (icon, zh, en) = apps[at % apps.len()];
    Row { id: format!("app-{at}").into(), lead: Some(draw(move |_, _| Icon::new(icon).size(Size::Xl).paint(Tone::Accent).into_any_element())), title: vec![Span::new(say(cx, zh, en))], presses: true, ..Row::default() }
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    super::image::serve(cx);
    let start = now(cx);
    let group = |id: &'static str, zh, en, count, collapsed| Group { id: id.into(), title: say(cx, zh, en), count, collapsed };
    let groups = vec![group("today", "今天", "Today", 4, false), group("week", "这周", "This week", 3, true), group("old", "更早", "Earlier", 2, false)];
    let shots = cx.new(|cx| Grid::new(GridSpec { name: say(cx, "截图历史", "Screenshots"), total: 9, groups, columns: Columns::Least(110.0), tallest: Some(460.0), ..GridSpec::default() }, cx));
    let rows = (0..9).map(|at| shot(at, start, cx)).collect();
    shots.update(cx, |grid, cx| {
        grid.set_ways(Ways { many: true, sorts: true, menu: Some(std::rc::Rc::new(super::context_menu::rows)), ..Ways::default() }, cx);
        grid.put_rows(0, rows, cx);
        grid.choose(vec!["shot-1".into()], cx);
    });
    let tiles = cx.new(|cx| Grid::new(GridSpec { name: say(cx, "启动台", "Launcher"), total: 6, columns: Columns::Least(84.0), look: Look::Tile, picks: true, tallest: Some(260.0), ..GridSpec::default() }, cx));
    let rows = (0..6).map(|at| app(at, cx)).collect();
    tiles.update(cx, |grid, cx| {
        grid.set_ways(Ways { digits: Some(0), ..Ways::default() }, cx);
        grid.put_rows(0, rows, cx);
        grid.pick(Some("app-2".into()), cx);
    });
    let keys = cx.new(|cx| Grid::new(GridSpec { name: say(cx, "计算器", "Calculator"), total: 12, columns: Columns::Count(4), look: Look::Tile, gap: Size::Xs, tallest: Some(220.0), ..GridSpec::default() }, cx));
    let rows = ["7", "8", "9", "÷", "4", "5", "6", "×", "1", "2", "3", "−"].iter().map(|key| Row { presses: true, ..Row::new(*key, *key) }).collect();
    keys.update(cx, |grid, cx| grid.put_rows(0, rows, cx));
    let waiting = cx.new(|cx| Grid::new(GridSpec { name: say(cx, "还没到", "Waiting"), total: 3, columns: Columns::Count(3), tallest: Some(130.0), ..GridSpec::default() }, cx));
    let shapes = [1.6, 0.7, 1.0, 0.56, 1.33, 2.2, 0.8, 1.0, 0.62, 1.78, 0.75, 1.2];
    let fall = cx.new(|cx| Grid::new(GridSpec { name: say(cx, "照片", "Photos"), total: 12, columns: Columns::Least(100.0), look: Look::Waterfall, ratios: shapes.as_slice().into(), tallest: Some(420.0), ..GridSpec::default() }, cx));
    let rows = shapes.iter().take(11).enumerate().map(|(at, ratio)| {
        let (ratio, name) = (*ratio, say(cx, "照片", "Photo"));
        let words = name.clone();
        Row {
            id: format!("photo-{at}").into(),
            lead: Some(draw(move |_, _| Image::new("picture", Source::Key("desk".into()), words.clone()).ratio(ratio).into_any_element())),
            title: vec![Span::new(name)],
            presses: true,
            ..Row::default()
        }
    }).collect();
    fall.update(cx, |grid, cx| {
        grid.set_ways(Ways { many: true, ..Ways::default() }, cx);
        grid.put_rows(0, rows, cx);
        grid.choose(vec!["photo-1".into()], cx);
    });
    let none = cx.new(|cx| Grid::new(GridSpec { name: say(cx, "空的", "Empty"), ..GridSpec::default() }, cx));
    vec![
        state("pictures, groups, one picked", move |_, _| shots.clone()),
        state("tiles as wide as they need, digits", move |_, _| tiles.clone()),
        state("four columns", move |_, _| div().max_w(px(260.0)).child(keys.clone())),
        state("cells on their way", move |_, _| waiting.clone()),
        state("waterfall, one picked, one on its way", move |_, _| fall.clone()),
        state("nothing", move |_, _| div().child(none.clone()).child(Text::plain("under", ""))),
    ]
}
