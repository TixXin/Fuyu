use std::collections::HashMap;

use app_kit::{Look, Size, Theme, Tone, scope, badge::{Badge, BadgeKind}, button::Button, icon::Icon, input::draw, list::{Group, List, ListEvent, ListSpec, Row, Ways}, progress::Progress, text::{Span, Text}, time_text::{Clock, TimeText}, Amount};
use gpui::{App, AppContext, IntoElement, ParentElement, SharedString, Styled, Window, div, linear_color_stop, linear_gradient, px};

use super::{State, now, say, state};

fn issue(at: usize, start: u64, cx: &App) -> Row {
    let titles = [
        ("贴边以后重启，岛画错了地方", "The island is drawn in the wrong place after a restart"),
        ("剪贴板里的图片粘贴两次才出来", "Pasting an image from the clipboard needs two tries"),
        ("想要一个只显示倒计时的收起样子，名字很长很长的时候也要放得下，不要挤到右边的时间", "Show only the countdown when collapsed, even when the name is very very long and wants all the room"),
        ("设置搜索找不到「快捷键」", "Settings search cannot find “hotkey”"),
    ];
    let (zh, en) = titles[at % titles.len()];
    let open = at < 4;
    let (label, close, number, working) = (say(cx, "缺陷", "bug"), say(cx, "关掉", "Close"), 731 - at, say(cx, "修复中", "Fixing"));
    let inside = say(cx, "复现：贴到右边缘，退出再打开。系统缩放 150%。", "Steps: dock to the right edge, quit, open again. Display scale 150%.");
    Row {
        id: format!("issue-{at}").into(),
        lead: Some(draw(move |_, _| Icon::new(if open { "circle-dot" } else { "circle-check" }).paint(if open { Tone::Good } else { Tone::Info }).into_any_element())),
        title: if at == 3 { vec![Span::new(say(cx, "设置搜索找不到「", "Settings search cannot find “")), Span::new(say(cx, "快捷键", "hotkey")).mark(), Span::new(say(cx, "」", "”"))] } else { vec![Span::new(say(cx, zh, en))] },
        meta: vec![
            draw(move |_, _| Text::plain("number", format!("#{number}")).into_any_element()),
            draw(move |_, _| Badge::text(label.clone()).paint(Tone::Danger).into_any_element()),
            draw(move |_, _| TimeText::new("when", Clock::Ago(start.saturating_sub(at as u64 * 3_100_000))).into_any_element()),
        ],
        extra: (at == 1).then(|| draw(move |_, _| Progress::new("p", working.clone(), Amount::Value(0.6)).size(Size::Xs).into_any_element())),
        trail: vec![draw(move |_, _| Badge::new(BadgeKind::Count(u32::try_from(at * 3 + 1).unwrap_or(1))).into_any_element())],
        below: if at == 1 || at == 2 { vec![draw(move |_, _| Text::plain("below", "267K").into_any_element())] } else { Vec::new() },
        keeps: (at == 1 || at == 2).then_some(0),
        card: match at { 1 => Some(Tone::Warn), 2 => Some(Tone::Plain), _ => None },
        buttons: vec![draw(move |_, _| Button::icon_only("close", "check", close.clone()).size(Size::Xs).into_any_element())],
        presses: true,
        doubles: false,
        inside: (at == 0).then(|| draw(move |_, _| Text::plain("inside", inside.clone()).size(Size::S).paint(Tone::Dim).into_any_element())),
    }
}

pub fn clip(at: usize, start: u64, cx: &App) -> Row {
    let texts = [
        ("cargo test -p app-kit list::", "cargo test -p app-kit list::", "Terminal"),
        ("明天下午三点在二楼开会，记得带上合同和上次的报价单，还有那份改过的计划", "Meeting on the second floor at three tomorrow, bring the contract, the last quote and the revised plan", "WeChat"),
        ("https://github.com/TixXin/fuyu", "https://github.com/TixXin/fuyu", "Chrome"),
        ("#3B82F6", "#3B82F6", "Figma"),
    ];
    let (zh, en, from) = texts[at % texts.len()];
    let icon = ["terminal", "type", "link", "palette"][at % 4];
    Row {
        id: format!("clip-{at}").into(),
        lead: Some(draw(move |_, _| Icon::new(icon).paint(Tone::Dim).into_any_element())),
        title: vec![Span::new(say(cx, zh, en))],
        meta: vec![
            draw(move |_, _| Text::plain("from", from).into_any_element()),
            draw(move |_, _| TimeText::new("when", Clock::Ago(start.saturating_sub(at as u64 * 310_000))).into_any_element()),
        ],
        extra: (at % 5 == 1).then(|| draw(move |_, _| Text::plain("more", "OCR").size(Size::S).paint(Tone::Dim).into_any_element())),
        presses: true,
        ..Row::default()
    }
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let start = now(cx);
    let group = |id: &'static str, title: SharedString, count: usize, collapsed: bool| Group { id: id.into(), title, count, collapsed };
    let groups = vec![group("open", say(cx, "开着", "Open"), 4, false), group("closed", say(cx, "关了", "Closed"), 2, false), group("old", say(cx, "很早以前", "Long ago"), 3, true)];
    let grouped = cx.new(|cx| List::new(ListSpec { name: say(cx, "问题", "Issues"), total: 9, groups, picks: true, tallest: Some(520.0), ..ListSpec::default() }, cx));
    let rows = (0..9).map(|at| issue(at, start, cx)).collect();
    grouped.update(cx, |list, cx| {
        list.put_rows(0, rows, cx);
        list.pick(Some("issue-1".into()), cx);
        list.set_badges(HashMap::from([("closed".into(), "2 / 40".into()), ("old".into(), "".into())]), cx);
    });
    let long = cx.new(|cx| List::new(ListSpec { name: say(cx, "历史", "History"), total: 5000, ..ListSpec::default() }, cx));
    cx.subscribe(&long, |list, event: &ListEvent, cx| {
        if let ListEvent::Need(range) = event {
            let rows = range.clone().map(|at| Row { presses: true, ..Row::new(format!("row-{at}"), format!("{} / 5000", at + 1)) }).collect();
            list.update(cx, |list, cx| list.put_rows(range.start, rows, cx));
        }
    })
    .detach();
    let waiting = cx.new(|cx| List::new(ListSpec { name: say(cx, "还没到", "Waiting"), total: 3, tallest: Some(160.0), ..ListSpec::default() }, cx));
    let many = cx.new(|cx| List::new(ListSpec { name: say(cx, "剪贴板", "Clipboard"), total: 4, tallest: Some(300.0), ..ListSpec::default() }, cx));
    let clips = (0..4).map(|at| clip(at, start, cx)).collect();
    many.update(cx, |list, cx| {
        list.set_ways(Ways { many: true, sorts: true, digits: Some(0), menu: Some(std::rc::Rc::new(super::context_menu::rows)), renames: true, ..Ways::default() }, cx);
        list.put_rows(0, clips, cx);
        list.choose(vec!["clip-1".into(), "clip-2".into()], cx);
    });
    let slabs = cx.new(|cx| List::new(ListSpec { name: say(cx, "会话", "Sessions"), total: 4, tallest: Some(320.0), ..ListSpec::default() }, cx));
    let cards = [Tone::Dim, Tone::Accent, Tone::Warn, Tone::Dim].into_iter().enumerate().map(|(at, tone)| Row {
        card: Some(tone),
        extra: (at < 3).then(|| draw(|_, cx| Text::plain("extra", say(cx, "工作中 · 运行命令", "Working · Running a command")).size(Size::S).into_any_element())),
        ..clip(at, start, cx)
    }).collect();
    slabs.update(cx, |list, cx| list.put_rows(0, cards, cx));
    vec![
        state("glass cards", move |_, cx| {
            let ground = if Theme::of(cx).look == Look::Dark { [0x00_0000, 0x2d_2d3d] } else { [0xff_ffff, 0xc8_ccd8] }.map(gpui::rgb);
            let ground = linear_gradient(180.0, linear_color_stop(ground[0], 0.0), linear_color_stop(ground[1], 1.0));
            div().p(px(12.0)).bg(ground).child(scope(Theme::of(cx), slabs.clone()).glass(true))
        }),
        state("many picked, sorted by dragging, digits", move |_, _| many.clone()),
        state("groups, picked, open row", move |_, _| grouped.clone()),
        state("5000 rows", move |_, _| div().h(px(130.0)).child(long.clone())),
        state("rows on their way", move |_, _| waiting.clone()),
    ]
}
