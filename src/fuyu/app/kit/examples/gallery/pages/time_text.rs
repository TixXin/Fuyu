use app_kit::{Size, Tone, stack::Stack, text::Text, time_text::{Clock, TimeText}};
use gpui::{App, ParentElement, Window};

use super::{State, now, say, state};

const MINUTE: u64 = 60_000;

fn line(cx: &App, at: usize, zh: &'static str, en: &'static str, clock: Clock) -> Stack {
    Stack::new(("line", at)).across().child(Text::plain("name", say(cx, zh, en)).paint(Tone::Dim).grow(true)).child(TimeText::new("time", clock))
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let start = now(cx);
    vec![
        state("kinds", move |_, cx| {
            Stack::new("s").gap(Size::S).children([
                line(cx, 0, "倒计时", "Countdown", Clock::Countdown(start + 25 * MINUTE)),
                line(cx, 1, "超过一小时", "Over an hour", Clock::Countdown(start + 95 * MINUTE)),
                line(cx, 2, "超过一天", "Over a day", Clock::Countdown(start + 3000 * MINUTE)),
                line(cx, 3, "正计时", "Elapsed", Clock::Elapsed(start - 7 * MINUTE)),
                line(cx, 4, "停着", "Held", Clock::Held(90_000)),
                line(cx, 5, "现在", "Now", Clock::Now { zone: None }),
                line(cx, 6, "东京", "Tokyo", Clock::Now { zone: Some("Asia/Tokyo".into()) }),
            ])
        }),
        state("how long ago", move |_, cx| {
            Stack::new("s").gap(Size::S).children([0, 5, 200, 4000, 30_000, 700_000].into_iter().enumerate().map(|(at, minutes)| line(cx, at, "收到", "Received", Clock::Ago(start.saturating_sub(minutes * MINUTE)))))
        }),
        state("large", move |_, _| TimeText::new("t", Clock::Countdown(start + 25 * MINUTE)).size(Size::Xl).paint(Tone::Accent).bold(true)),
    ]
}
