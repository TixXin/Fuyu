use app_kit::{Amount, Size, Tone, progress::{Arc, Progress, ProgressStyle}, stack::Stack, text::Text};
use gpui::{App, ParentElement, SharedString, Window};

use super::{State, now, say, state};

const STEPS: [(f64, Tone); 3] = [(0.0, Tone::Good), (0.7, Tone::Warn), (0.9, Tone::Danger)];

fn done(cx: &App) -> SharedString {
    say(cx, "完成了多少", "Done")
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let start = now(cx);
    vec![
        state("bars", |_, cx| Stack::new("s").children([0.0, 0.02, 0.45, 1.0].into_iter().enumerate().map(|(at, value)| Progress::new(("p", at), done(cx), Amount::Value(value))))),
        state("sizes, changing tone", |_, cx| {
            Stack::new("s").children([(Size::Xs, 0.3), (Size::S, 0.5), (Size::M, 0.75), (Size::L, 0.85), (Size::Xl, 0.95)].into_iter().enumerate().map(|(at, (size, value))| Progress::new(("p", at), done(cx), Amount::Value(value)).size(size).steps(STEPS)))
        }),
        state("walking, unknown", move |_, cx| Stack::new("s").child(Progress::new("a", done(cx), Amount::Span { from: start.saturating_sub(60_000), until: start + 90_000 })).child(Progress::new("b", done(cx), Amount::Unknown))),
        state("range", |_, cx| Progress::new("p", say(cx, "今天的温度", "Temperature today"), Amount::Value(0.55)).range(0.3, 0.8).paint(Tone::Warn)),
        state("cells", |_, cx| Stack::new("s").child(Progress::new("a", done(cx), Amount::Value(0.42)).style(ProgressStyle::Cells(10))).child(Progress::new("b", done(cx), Amount::Value(0.92)).style(ProgressStyle::Cells(30)).size(Size::L).steps(STEPS))),
        state("rings", |_, cx| {
            Stack::new("s").across().gap(Size::Xl).wrap(true).children([(Size::Xs, 0.3), (Size::S, 0.6), (Size::M, 0.8), (Size::L, 0.25)].into_iter().enumerate().map(|(at, (size, value))| {
                let ring = Progress::new(("p", at), done(cx), Amount::Value(value)).style(ProgressStyle::Ring).size(size).steps(STEPS);
                if matches!(size, Size::M | Size::L) { ring.center(Text::plain("c", format!("{:.0}", value * 100.0))) } else { ring }
            }))
        }),
        state("ring of parts, unknown", |_, cx| {
            Stack::new("s").across().gap(Size::Xl).child(Progress::new("parts", done(cx), Amount::Value(0.75)).style(ProgressStyle::Ring).size(Size::L).arcs([Arc::new(0.4, Tone::Accent), Arc::new(0.2, Tone::Warn), Arc::new(0.15, Tone::Good)])).child(Progress::new("unknown", done(cx), Amount::Unknown).style(ProgressStyle::Ring).size(Size::L))
        }),
    ]
}
