use app_kit::{
    Amount, Live, Tone,
    button::ButtonStyle,
    icon::IconSource,
    text::Span,
    time_text::Clock,
    timed_text::{Fill, Sung, SungLook, TimedLine, TimedWord},
};
use app_shell_core::{
    arbiter::{
        attention::Cause,
        banner::{Banner, Button, Closed},
        lane::Lane,
        limits::{BODY_MAX, BUTTON_MAX, BUTTONS_MAX, TITLE_MAX, cut},
    },
    bar::lanes::Side,
};
use app_shell_ui::{HoverButton, HoverCover, HoverEntry, LineEntry, Notice, TrailEntry};
use fuyu_view as view;
use gpui::SharedString;

const SEALED: &str = "sealed ";

#[derive(Clone, Copy)]
pub struct Assets<'a> {
    pub svg: &'a dyn Fn(&str) -> Option<IconSource>,
    pub picture: &'a dyn Fn(&str) -> Option<SharedString>,
}

pub fn key(plugin: &str, id: &str) -> SharedString {
    format!("{plugin}#{id}").into()
}

fn tone(tone: view::Tone) -> Tone {
    match tone {
        view::Tone::Plain => Tone::Plain,
        view::Tone::Dim => Tone::Dim,
        view::Tone::Accent => Tone::Accent,
        view::Tone::Good => Tone::Good,
        view::Tone::Warn => Tone::Warn,
        view::Tone::Danger => Tone::Danger,
        view::Tone::Info => Tone::Info,
    }
}

fn lane(level: view::Level) -> Lane {
    match level {
        view::Level::Ambient => Lane::Ambient,
        view::Level::Active => Lane::Ongoing,
        view::Level::Urgent => Lane::NeedsYou,
    }
}

pub fn icon(source: &view::IconSource, assets: Assets) -> Option<IconSource> {
    match source {
        view::IconSource::Name(name) => Some(IconSource::Name(name.clone().into())),
        view::IconSource::Emoji(emoji) => Some(IconSource::Emoji(emoji.clone().into())),
        view::IconSource::Asset(path) if view::IconSource::is_svg(path) => (assets.svg)(path),
        view::IconSource::Asset(path) => (assets.picture)(path).map(IconSource::Key),
        view::IconSource::FileType(ending) => Some(IconSource::FileType(ending.clone().into())),
        view::IconSource::Swatch(color) => u32::from_str_radix(color.trim_start_matches('#'), 16).ok().map(IconSource::Swatch),
    }
}

fn clock(clock: &view::Clock) -> Clock {
    let zone = |zone: &String| (!zone.is_empty()).then(|| SharedString::from(zone.clone()));
    match clock {
        view::Clock::Countdown(until) => Clock::Countdown(*until),
        view::Clock::Elapsed(from) => Clock::Elapsed(*from),
        view::Clock::Ago(at) => Clock::Ago(*at),
        view::Clock::At { at, zone: own } => Clock::At { at: *at, zone: zone(own) },
        view::Clock::Now { zone: own } => Clock::Now { zone: zone(own) },
        view::Clock::Held(millis) => Clock::Held(*millis),
    }
}

fn amount(amount: &view::Amount) -> Amount {
    match amount {
        view::Amount::Value(value) => Amount::Value(*value),
        view::Amount::Span { from, until } => Amount::Span { from: *from, until: *until },
        view::Amount::Live(_) => Amount::Unknown,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrival {
    pub by_user: bool,
    pub at: f64,
}

fn cause(banner: &view::Banner, arrival: Arrival) -> Cause {
    let answerable = !banner.buttons.is_empty() || banner.content.is_some();
    match banner.level {
        view::Level::Urgent if answerable => Cause::NeedsAnswer,
        _ if arrival.by_user => Cause::UserEvent { at: arrival.at },
        _ => Cause::Plugin,
    }
}

fn packed(button: &view::Button) -> String {
    if button.seal.is_empty() { button.on.0.clone() } else { format!("{SEALED}{}\n{}", button.seal, button.on.0) }
}

pub fn unpacked(action: String) -> (view::Action, String) {
    let sealed = action.strip_prefix(SEALED).and_then(|rest| rest.split_once('\n'));
    match sealed {
        Some((seal, action)) => (view::Action(action.to_owned()), seal.to_owned()),
        None => (view::Action(action), String::new()),
    }
}

pub fn closed(why: Closed) -> fuyu_api::Closed {
    match why {
        Closed::Dismissed => fuyu_api::Closed::Dismissed,
        Closed::Expired => fuyu_api::Closed::Expired,
        Closed::Acted => fuyu_api::Closed::Acted,
        Closed::Withdrawn => fuyu_api::Closed::Withdrawn,
        Closed::HandedBack => fuyu_api::Closed::HandedBack,
    }
}

pub fn notice(plugin: &str, id: &str, banner: &view::Banner, page: Option<SharedString>, arrival: Arrival, assets: Assets) -> Notice {
    let button = |button: &view::Button| Button { action: packed(button), label: button.label.clone(), delay_ms: button.waits_ms(), danger: button.tone == view::Tone::Danger, primary: button.style == view::ButtonStyle::Primary, after_reading: button.after_reading, disabled: button.disabled, busy: button.busy, confirm: button.confirm.clone(), shortcut: button.shortcut.clone() };
    let buttons = banner.buttons.iter().map(button).collect();
    Notice {
        banner: Banner {
            plugin: plugin.to_owned(),
            id: id.to_owned(),
            lane: lane(banner.level),
            cause: cause(banner, arrival),
            stack: None,
            title: banner.title.clone(),
            body: banner.body.clone(),
            icon: None,
            buttons,
            has_view: banner.content.is_some(),
            sealed: banner.buttons.iter().any(|button| !button.seal.is_empty()),
            lasts_ms: (banner.ttl_ms > 0).then_some(banner.ttl_ms as f64),
        },
        icon: banner.icon.as_ref().and_then(|source| icon(source, assets)),
        tone: tone(banner.tone),
        on: banner.on.0.clone(),
        page: page.filter(|_| banner.on.is_empty()),
    }
}

fn sung(sung: &view::Sung, fallback: &str, assets: Assets) -> Sung {
    let mut line = TimedLine {
        from: sung.line.from,
        until: sung.line.until,
        text: sung.line.text.clone().into(),
        words: sung
            .line
            .words
            .iter()
            .map(|word| TimedWord::new(word.text.clone(), word.from, word.until))
            .collect(),
        translation: sung.line.translation.clone().into(),
    };
    if line.text.is_empty() && line.words.is_empty() && !fallback.is_empty() {
        line.text = fallback.to_owned().into();
    }
    let playhead = match sung.playhead {
        view::Playhead::At(millis) => Live::number(millis as f64),
        view::Playhead::Walking { millis, at, rate } => Live::walking(millis as f64, at, rate),
        view::Playhead::Live(_) => Live::default(),
    };
    let fill = match sung.fill {
        view::TimedFill::Smooth => Fill::Smooth,
        view::TimedFill::Words => Fill::Words,
        view::TimedFill::Whole => Fill::Whole,
    };
    let look = &sung.look;
    let cover = (!look.cover.is_empty()).then(|| (assets.picture)(&look.cover)).flatten().unwrap_or_default();
    let look = SungLook { color: look.color, cover, dim: look.dim, glow: look.glow, no_follow: look.no_follow };
    Sung { line, playhead, fill, look }
}

pub fn entry(plugin: &str, id: &str, trail: &view::Trail, rank: u32, page: Option<SharedString>, assets: Assets) -> TrailEntry {
    let sung = trail.sung.as_ref().map(|item| sung(item, &trail.text, assets));
    let text = if !trail.text.is_empty() {
        trail.text.clone().into()
    } else {
        sung.as_ref().map(Sung::text).unwrap_or_default()
    };
    TrailEntry {
        key: key(plugin, id),
        plugin: plugin.to_owned().into(),
        name: trail.name.clone().into(),
        icon: trail.icon.as_ref().and_then(|source| icon(source, assets)),
        text,
        sung,
        time: trail.time.as_ref().map(clock),
        progress: trail.progress.as_ref().map(amount),
        tone: tone(trail.tone),
        lane: lane(trail.level),
        side: match trail.side {
            view::Side::Left => Side::Left,
            view::Side::Right => Side::Right,
        },
        center: trail.center,
        rank,
        page: page.filter(|_| trail.on.is_empty()),
    }
}

fn span(span: &view::Span) -> Span {
    let own = (span.tone != view::Tone::Plain).then(|| tone(span.tone));
    Span { text: span.text.clone().into(), bold: span.bold, mark: span.mark, link: span.link.clone().into(), tone: own }
}

pub fn line(plugin: &str, id: &str, line: &view::Line, page: Option<SharedString>, assets: Assets) -> LineEntry {
    LineEntry {
        key: key(plugin, id),
        plugin: plugin.to_owned().into(),
        icon: line.icon.as_ref().and_then(|source| icon(source, assets)),
        spans: line.spans.iter().map(span).collect(),
        lane: lane(line.level),
        lasts_ms: (line.ttl_ms > 0).then_some(line.ttl_ms as f64),
        page: page.filter(|_| line.on.is_empty()),
        ..LineEntry::default()
    }
}

fn button_style(style: view::ButtonStyle) -> ButtonStyle {
    match style {
        view::ButtonStyle::Plain => ButtonStyle::Plain,
        view::ButtonStyle::Primary => ButtonStyle::Primary,
        view::ButtonStyle::Ghost => ButtonStyle::Ghost,
    }
}

fn hover_button(button: &view::Button, assets: Assets) -> HoverButton {
    HoverButton {
        action: packed(button),
        label: cut(&button.label, BUTTON_MAX).into(),
        name: cut(&button.name, TITLE_MAX).into(),
        icon: button.icon.as_ref().and_then(|source| icon(source, assets)),
        style: button_style(button.style),
        tone: tone(button.tone),
        busy: button.busy,
        disabled: button.disabled,
        shortcut: button.shortcut.clone().into(),
        confirm: (!button.confirm.is_empty()).then(|| cut(&button.confirm, BUTTON_MAX).into()),
        delay_ms: button.waits_ms(),
    }
}

pub fn hover(plugin: &str, id: &str, hover: &view::Hover, page: Option<SharedString>, assets: Assets) -> HoverEntry {
    let cover = (!hover.cover.is_empty()).then(|| HoverCover::Key((assets.picture)(&hover.cover).unwrap_or_default()));
    let has_action = !hover.on.is_empty();
    HoverEntry {
        key: key(plugin, id),
        plugin: plugin.to_owned().into(),
        title: cut(&hover.title, TITLE_MAX).into(),
        body: cut(&hover.body, BODY_MAX).into(),
        badge: cut(&hover.badge, BUTTON_MAX).into(),
        cover,
        icon: hover.icon.as_ref().and_then(|source| icon(source, assets)),
        tone: tone(hover.tone),
        lane: lane(hover.level),
        buttons: hover.buttons.iter().take(BUTTONS_MAX).map(|button| hover_button(button, assets)).collect(),
        urgent_ms: (hover.urgent_ms > 0).then_some(hover.urgent_ms as f64),
        has_action,
        page: page.filter(|_| !has_action),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use super::*;

    const NONE: Assets<'static> = Assets { svg: &|_| None, picture: &|_| None };

    fn caused(level: view::Level, by_user: bool, buttons: usize) -> (Lane, Cause) {
        let buttons = vec![view::button("ok"); buttons];
        let banner = view::Banner { title: "t".into(), level, buttons, ..view::Banner::default() };
        let notice = notice("@a/b", "c", &banner, None, Arrival { by_user, at: 5.0 }, NONE);
        (notice.banner.lane, notice.banner.cause)
    }

    #[test]
    fn a_picture_stands_where_an_icon_does_and_an_svg_stays_a_line_drawing() {
        let finds = Assets { svg: &|path| (path == "a.svg").then(|| IconSource::Svg(Arc::from(&b"<svg/>"[..]))), picture: &|path| (path == "blob:7").then(|| "key".into()) };
        let of = |path: &str| Some(view::IconSource::Asset(path.into()));
        let trail = |path| entry("@a/b", "c", &view::Trail { icon: of(path), ..view::Trail::default() }, 0, None, finds).icon;
        assert_eq!(trail("blob:7"), Some(IconSource::Key("key".into())));
        assert_eq!(trail("a.svg"), Some(IconSource::Svg(Arc::from(&b"<svg/>"[..]))));
        assert_eq!((trail("blob:8"), trail("b.svg")), (None, None));
        let below = line("@a/b", "c", &view::Line { icon: of("blob:7"), ..view::Line::default() }, None, finds);
        assert_eq!(below.icon, Some(IconSource::Key("key".into())));
        let banner = view::Banner { icon: of("blob:7"), ..view::Banner::default() };
        assert_eq!(notice("@a/b", "c", &banner, None, Arrival { by_user: false, at: 0.0 }, finds).icon, Some(IconSource::Key("key".into())));
    }

    #[test]
    fn only_a_banner_that_can_be_answered_waits_for_an_answer() {
        let fresh = Cause::UserEvent { at: 5.0 };
        assert_eq!(caused(view::Level::Active, true, 0), (Lane::Ongoing, fresh.clone()));
        assert_eq!(caused(view::Level::Active, false, 1), (Lane::Ongoing, Cause::Plugin));
        assert_eq!(caused(view::Level::Urgent, true, 0), (Lane::NeedsYou, fresh));
        assert_eq!(caused(view::Level::Urgent, false, 0), (Lane::NeedsYou, Cause::Plugin));
        assert_eq!(caused(view::Level::Urgent, false, 1), (Lane::NeedsYou, Cause::NeedsAnswer));
    }

    #[test]
    fn a_button_keeps_its_wait_and_its_warning() {
        let allow = view::Button { delay_ms: 500, disabled: true, busy: true, confirm: "Sure?".into(), ..view::button("allow") };
        let banner = view::Banner { title: "t".into(), buttons: vec![allow, view::button("deny").danger()], ..view::Banner::default() };
        let made = notice("@a/b", "c", &banner, None, Arrival { by_user: false, at: 0.0 }, NONE).banner.buttons;
        assert!(made[0].disabled && made[0].busy && made[0].confirm == "Sure?");
        assert!(!made[0].travels());
        let kept: Vec<_> = made.iter().map(|button| (button.label.as_str(), button.delay_ms, button.danger)).collect();
        assert_eq!(kept, [("allow", 500, false), ("deny", 0, true)]);
    }

    #[test]
    fn a_button_that_answers_for_the_user_carries_its_seal_and_waits() {
        let plain = view::button("later").on(1);
        let allow = view::button("allow").on(2).seals("s");
        let banner = view::Banner { title: "t".into(), buttons: vec![plain, allow], ..view::Banner::default() };
        let made = notice("@a/b", "c", &banner, None, Arrival { by_user: false, at: 0.0 }, NONE).banner.buttons;
        let kept: Vec<_> = made.into_iter().map(|button| (button.delay_ms, unpacked(button.action))).collect();
        let on = |action: &str, seal: &str| (view::Action(action.into()), seal.to_owned());
        assert_eq!(kept, [(0, on("1", "")), (500, on("2", "s"))]);
    }

    #[test]
    fn a_banner_with_its_own_action_keeps_it_and_otherwise_remembers_the_first_page() {
        let page = Some(SharedString::from("@a/b#p"));
        let plain = view::Banner { title: "t".into(), ..view::Banner::default() };
        let made = notice("@a/b", "c", &plain, page.clone(), Arrival { by_user: false, at: 0.0 }, NONE);
        assert_eq!((made.on.as_str(), made.page), ("", page.clone()));
        let pressed = view::Banner { on: view::Action("open".into()), ..plain };
        let made = notice("@a/b", "c", &pressed, page, Arrival { by_user: false, at: 0.0 }, NONE);
        assert_eq!((made.on.as_str(), made.page), ("open", None));
    }

    #[test]
    fn a_trail_with_its_own_action_does_not_open_a_page() {
        let page = Some(SharedString::from("@a/b#p"));
        let plain = view::Trail { name: "n".into(), ..view::Trail::default() };
        assert_eq!(entry("@a/b", "c", &plain, 0, page.clone(), NONE).page, page);
        let pressed = view::Trail { on: view::Action("1".into()), ..plain };
        assert_eq!(entry("@a/b", "c", &pressed, 0, page, NONE).page, None);
    }

    #[test]
    fn a_trail_with_sung_converts_playhead_and_fill_and_treats_live_as_not_started() {
        let line = view::TimedLine::of_words([view::timed_word("hi ", 100, 300), view::timed_word("all", 300, 600)]);
        let make = |playhead, fill| {
            let trail = view::Trail {
                name: "lyrics".into(),
                text: "hi all".into(),
                sung: Some(view::Sung { line: line.clone(), playhead, fill, look: Default::default() }),
                ..view::Trail::default()
            };
            entry("@a/b", "c", &trail, 0, None, NONE).sung.expect("sung")
        };
        let paused = make(view::Playhead::At(250), view::TimedFill::Smooth);
        assert_eq!((paused.playhead, paused.fill, paused.line.words.len()), (Live::number(250.0), Fill::Smooth, 2));
        let walking = make(view::Playhead::Walking { millis: 100, at: 500, rate: 1.5 }, view::TimedFill::Words);
        assert_eq!((walking.playhead, walking.fill), (Live::walking(100.0, 500, 1.5), Fill::Words));
        let live = make(view::Playhead::Live("song".into()), view::TimedFill::Whole);
        assert_eq!((live.playhead.at(1_000), live.playhead, live.fill), (None, Live::default(), Fill::Whole));
    }

    #[test]
    fn a_line_without_a_time_of_its_own_leaves_the_time_to_the_island() {
        let page = Some(SharedString::from("@a/b#p"));
        let plain = view::Line { spans: vec![view::Span::new("words").bold()], ..view::Line::default() };
        let made = line("@a/b", "c", &plain, page.clone(), NONE);
        assert_eq!((made.lasts_ms, made.page, made.spans[0].bold, made.spans[0].tone), (None, page.clone(), true, None));
        let pressed = view::Line { on: view::Action("1".into()), ttl_ms: 1500, ..plain };
        let made = line("@a/b", "c", &pressed, page, NONE);
        assert_eq!((made.lasts_ms, made.page), (Some(1500.0), None));
    }

    #[test]
    fn a_hover_card_takes_its_cover_sealed_buttons_and_page_or_action() {
        let finds = Assets { svg: &|_| None, picture: &|path| (path == "blob:3").then(|| "cover-key".into()) };
        let page = Some(SharedString::from("@a/b#p"));
        let buttons = vec![view::button("one").primary().on(1), view::button("two").on(2).seals("s"), view::button("three").on(3)];
        let card = view::Hover { title: "Song".into(), body: "Artist".into(), badge: "2".into(), cover: "blob:3".into(), level: view::Level::Urgent, buttons, urgent_ms: 9_000, ..view::Hover::default() };
        let made = hover("@a/b", "c", &card, page.clone(), finds);
        assert_eq!((made.cover, made.lane, made.urgent_ms, made.has_action, made.page), (Some(HoverCover::Key("cover-key".into())), Lane::NeedsYou, Some(9_000.0), false, page.clone()));
        assert_eq!(made.buttons.len(), 2);
        assert_eq!((made.buttons[1].delay_ms, unpacked(made.buttons[1].action.clone())), (500, (view::Action("2".into()), "s".to_owned())));
        let acted = hover("@a/b", "c", &view::Hover { on: view::Action("go".into()), ..card }, page, finds);
        assert_eq!((acted.has_action, acted.page), (true, None));
    }
}
