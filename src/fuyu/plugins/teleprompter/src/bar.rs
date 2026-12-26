use fuyu_plugin::Env;
use fuyu_plugin::view::{Amount, IconSource, Level, Tone, Trail};

use crate::Teleprompter;
use crate::model::{BarStyle, build_timeline, format_percent, truncate_chars};

pub const BAR_ID: &str = "bar";
const BAR_TITLE_CHARS: usize = 12;

pub fn trail_of(state: &Teleprompter, env: &Env) -> Option<Trail> {
    let settings = state.effective_settings(env);
    if !settings.show_in_bar {
        return None;
    }
    let active = state.active_script()?;
    let timeline = build_timeline(&active.body, &settings);
    let now = env.now_ms();
    let pos = state.playback.current_position_ms(now, timeline.total_ms, settings.loop_playback);
    let prog = state.playback.progress(now, timeline.total_ms, settings.loop_playback);
    let pct = format_percent(prog);
    let label = if state.playback.playing || state.playback.has_started || prog > 0.0 {
        pct.clone()
    } else {
        env.t("bar.ready").to_owned()
    };

    let (icon, text) = match settings.bar_style {
        BarStyle::Percent => (None, label),
        BarStyle::Icon => (Some(IconSource::Name("scroll-text".to_owned())), label),
        BarStyle::Title => (None, format!("{} · {}", truncate_chars(&active.title, BAR_TITLE_CHARS), label)),
    };

    let progress = if state.playback.is_walking(timeline.total_ms) {
        let from = now.saturating_sub(pos);
        Some(Amount::span(from, from.saturating_add(timeline.total_ms)))
    } else if prog > 0.0 {
        Some(Amount::Value(prog))
    } else {
        None
    };

    Some(Trail::new()
        .with_icon(icon)
        .with_text(text)
        .with_progress(progress)
        .with_tone(if state.playback.playing { Tone::Accent } else { Tone::Plain })
        .with_level(if state.playback.playing { Level::Active } else { Level::Ambient })
        .with_name(format!("{} · {}", active.title, pct)))
}
