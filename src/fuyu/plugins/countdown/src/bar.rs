use fuyu_plugin::Cx;
use fuyu_plugin::view::{IconSource, Level, Tone, Trail};

use crate::labels::{bar_label, row_label};
use crate::model::{BarStyle, PastMode, Reading, Settings, bar_item, read_item};
use crate::{Act, BAR, Countdown};

fn build_trail(state: &Countdown, today: &str, cx: &Cx<Act>) -> Option<Trail> {
    if !state.ready {
        return None;
    }
    let settings = Settings::read(cx);
    if !settings.show_in_bar {
        return None;
    }
    let item = bar_item(&state.book.items, &settings, today)?;
    let reading = read_item(item, today);
    let short = bar_label(reading, cx);
    let full = row_label(reading, cx);
    let name = cx.tf("bar.name", &[("title", &item.title), ("reading", &full)]);
    let (icon, text) = match settings.bar_style {
        BarStyle::Days => (None, short),
        BarStyle::Icon => (Some(IconSource::Name("calendar-clock".into())), short),
        BarStyle::Title => (None, format!("{} {}", item.title, short)),
    };
    let tone = match reading {
        Reading::Today => Tone::Accent,
        Reading::Past(_) if settings.past_mode == PastMode::Dim => Tone::Dim,
        _ => Tone::Plain,
    };
    Some(Trail::new().with_icon(icon).with_text(text).with_name(name).with_tone(tone).with_level(Level::Ambient))
}

pub fn place(state: &Countdown, today: &str, cx: &mut Cx<Act>) {
    match build_trail(state, today, cx) {
        Some(trail) => cx.trail(BAR, &trail),
        None => cx.hide_trail(BAR),
    }
}
