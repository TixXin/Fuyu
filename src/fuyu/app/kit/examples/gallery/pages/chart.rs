use app_kit::{Tone, calendar_month::Day, chart::{Chart, ChartKind, RefLine, Series}, stack::Stack};
use gpui::{App, ParentElement, SharedString, Window};

use super::{State, say, state};

fn wave(at: usize, pace: f64, low: f64, high: f64) -> f64 {
    let turn = at as f64 * pace;
    low + (high - low) * (0.5 + 0.3 * turn.sin() + 0.2 * (turn * 2.7 + 1.0).cos())
}

fn hours(count: usize) -> Vec<SharedString> {
    (0..count).map(|at| format!("{}:{:02}", 8 + at / 6, at % 6 * 10).into()).collect()
}

fn days(cx: &App) -> Vec<SharedString> {
    ["一", "二", "三", "四", "五", "六", "日"].into_iter().zip(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]).map(|(zh, en)| say(cx, zh, en)).collect()
}

fn tokens(at: usize) -> f64 {
    if at % 7 > 4 || at.is_multiple_of(11) { 0.0 } else { (wave(at, 0.19, 0.0, 1.0).powi(2) * 9_000_000.0).round() }
}

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![
        state("lines, a limit, 3000 points", |_, cx| {
            let of = |name, pace, low, high| Series::new(name, (0..3000).map(move |at| wave(at, pace, low, high)));
            Chart::new("lines", say(cx, "占用", "Load"), ChartKind::Line).series([of(SharedString::from("CPU"), 0.004, 5.0, 60.0), of(say(cx, "内存", "Memory"), 0.0011, 55.0, 75.0), of(say(cx, "显卡", "Graphics"), 0.0065, 0.0, 40.0), of(say(cx, "磁盘", "Disk"), 0.0025, 20.0, 34.0)]).labels(hours(3000)).range(Some(0.0), Some(100.0)).unit("%").refs([RefLine::new(90.0, say(cx, "上限", "Limit")).paint(Tone::Danger)])
        }),
        state("area with a gap", |_, cx| {
            Chart::new("area", say(cx, "电量", "Battery"), ChartKind::Area).series([Series::new(say(cx, "电量", "Battery"), (0..60).map(|at| (!(24..30).contains(&at)).then(|| wave(at, 0.05, 20.0, 100.0))))]).labels(hours(60)).range(Some(0.0), Some(100.0)).unit("%").height(90.0)
        }),
        state("stacked bars", |_, cx| {
            let of = |name, shift: usize| Series::new(name, (0..7).map(move |at| (wave(at + shift, 0.9, 10.0, 90.0) * 1000.0).round()));
            Chart::new("bars", say(cx, "每天的用量", "Usage by day"), ChartKind::Bars).series([of("Claude", 0), of("Codex", 5), of("Gemini", 9)]).labels(days(cx)).stacked(true).height(110.0)
        }),
        state("bars side by side, below zero", |_, cx| {
            Chart::new("both", say(cx, "进出", "In and out"), ChartKind::Bars).series([Series::new(say(cx, "进", "In"), [30.0, 52.0, 18.0, 44.0]), Series::new(say(cx, "出", "Out"), [-12.0, -30.0, 6.0, -8.0])]).prefix("$").height(90.0)
        }),
        state("sparks", |_, cx| {
            let of = |id: &'static str, tone: Tone, pace: f64| Chart::new(id, say(cx, "走势", "Trend"), ChartKind::Spark).series([Series::new("", (0..40).map(move |at| wave(at, pace, 10.0, 12.0))).paint(tone)]);
            Stack::new("s").child(of("up", Tone::Good, 0.2)).child(of("down", Tone::Danger, 0.33))
        }),
        state("53 weeks", |_, cx| {
            let chart = Chart::new("heat", say(cx, "词元", "Tokens"), ChartKind::Heat).series([Series::new("", (0..365).map(tokens))]);
            match Day::new(2025, 12, 25) {
                Some(day) => chart.first_day(day),
                None => chart,
            }
        }),
        state("shares, nothing yet", |_, cx| {
            let of = |name, value: f64| Series::new(name, [value]);
            Stack::new("s").child(Chart::new("share", say(cx, "各家", "By app"), ChartKind::Share).series([of(SharedString::from("Claude Code"), 62.0), of(SharedString::from("Codex"), 21.0), of(SharedString::from("Gemini"), 9.0), of(SharedString::from("Kimi"), 5.0), of(SharedString::from("Qwen"), 2.6), of(say(cx, "其他", "Other"), 0.4)])).child(Chart::new("none", say(cx, "空的", "Empty"), ChartKind::Line).height(40.0))
        }),
    ]
}
