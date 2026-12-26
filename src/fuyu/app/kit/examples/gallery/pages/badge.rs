use app_kit::{Paint, Size, Tone, badge::{Badge, BadgeKind}, stack::Stack};
use gpui::{App, ParentElement, Window};

use super::{State, say, state};

fn row(badges: impl IntoIterator<Item = Badge>) -> Stack {
    Stack::new("s").across().wrap(true).gap(Size::M).children(badges)
}

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![
        state("tones", |_, cx| row(Tone::ALL.map(|tone| Badge::text(say(cx, "进行中", "Active")).paint(tone)))),
        state("solid", |_, cx| row(Tone::ALL.map(|tone| Badge::text(say(cx, "新", "New")).paint(tone).solid()))),
        state("counts", |_, _| row([1, 12, 99, 100].map(|count| Badge::new(BadgeKind::Count(count)).paint(Tone::Danger).solid()))),
        state("dots", |_, _| row(Tone::ALL.map(|tone| Badge::new(BadgeKind::Dot).paint(tone)))),
        state("keys", |_, _| row(["Ctrl+K", "Shift+Enter", "Esc", "Ctrl+Alt+Up"].map(|keys| Badge::new(BadgeKind::Key(keys.into()))))),
        state("own colour, blinking", |_, cx| row([Badge::text(say(cx, "工作", "Work")).paint(Paint::Custom(0xe0_4f9b)), Badge::text(say(cx, "录音中", "Recording")).paint(Tone::Danger).blink(true)])),
    ]
}
