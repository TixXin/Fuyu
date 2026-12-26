use app_kit::{Live, Size, Tone, metric::{Figure, Metric}, stack::Stack, time_text::Clock};
use gpui::{App, AppContext, ParentElement, Window};

use super::{State, now, say, state};

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let start = now(cx);
    let load = cx.new(|_| Live::number(37.0));
    vec![
        state("sizes", |_, _| Stack::new("s").children([Size::Xs, Size::S, Size::M, Size::L, Size::Xl].into_iter().enumerate().map(|(at, size)| Metric::new(("m", at), Figure::Text("23".into())).unit("°C").size(size)))),
        state("caption and change", |_, cx| {
            Stack::new("s")
                .across()
                .gap(Size::Xl)
                .child(Metric::new("up", Figure::Text("187.42".into())).caption(say(cx, "现价", "Price")).delta("+1.2%", Tone::Good))
                .child(Metric::new("down", Figure::Text("$3.18".into())).caption(say(cx, "今天花的", "Spent today")).delta("−8%", Tone::Danger))
        }),
        state("walking, bound", move |_, cx| {
            Stack::new("s")
                .across()
                .gap(Size::Xl)
                .child(Metric::new("left", Figure::Time(Clock::Countdown(start + 1_500_000))).caption(say(cx, "还剩", "Left")).paint(Tone::Accent))
                .child(Metric::new("load", Figure::Live(load.clone())).unit("%").caption(say(cx, "处理器", "Processor")))
        }),
        state("too long", |_, cx| Metric::new("long", Figure::Text("1,234,567,890,123,456".into())).size(Size::L).caption(say(cx, "放不下就省略", "Ends with an ellipsis"))),
    ]
}
