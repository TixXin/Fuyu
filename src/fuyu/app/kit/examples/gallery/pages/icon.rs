use app_kit::{Size, Tone, badge::BadgeKind, icon::{Icon, IconSource}, stack::Stack};
use gpui::{App, ParentElement, Window};

use super::{State, state};

fn row(icons: impl IntoIterator<Item = Icon>) -> Stack {
    Stack::new("s").across().wrap(true).gap(Size::Xl).children(icons)
}

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![
        state("sizes", |_, _| row([Size::Xs, Size::S, Size::M, Size::L, Size::Xl].map(|size| Icon::new("timer").size(size)))),
        state("tones", |_, _| row(Tone::ALL.map(|tone| Icon::new("bell").size(Size::L).paint(tone)))),
        state("emoji", |_, _| row(["🍵", "🎧", "✅"].map(|emoji| Icon::new(IconSource::Emoji(emoji.into())).size(Size::L)))),
        state("file types", |_, _| row(["png", "mp4", "zip", "rs", "pdf", "csv", "exe", ""].map(|ending| Icon::new(IconSource::FileType(ending.into())).size(Size::L)))),
        state("swatches", |_, _| row([0xff_5a5a, 0x3a_e489, 0x00_0000, 0xff_ffff].map(|color| Icon::new(IconSource::Swatch(color)).size(Size::L)))),
        state("badges", |_, _| row([BadgeKind::Dot, BadgeKind::Count(3), BadgeKind::Count(120)].map(|badge| Icon::new("mail").size(Size::L).badge(badge)))),
        state("turning, missing", |_, _| row([Icon::new("loader-circle").size(Size::L).spin(true), Icon::new("no-such-icon").size(Size::L)])),
    ]
}
