use std::time::Duration;

use app_kit::{Opt, Paint, Radius, Size, Tone, badge::BadgeKind, calendar_month::WeekStart, icon::IconSource, image::Fit, moving::{Course, Curve, Pose}, text::Span, time_text::Clock};
use fuyu_view as view;
use gpui::SharedString;

use crate::at::At;

pub(crate) fn tone(tone: view::Tone) -> Tone {
    match tone {
        view::Tone::Dim => Tone::Dim,
        view::Tone::Accent => Tone::Accent,
        view::Tone::Good => Tone::Good,
        view::Tone::Warn => Tone::Warn,
        view::Tone::Danger => Tone::Danger,
        view::Tone::Info => Tone::Info,
        _ => Tone::Plain,
    }
}

pub(crate) fn paint(given: view::Tone) -> Option<Paint> {
    (given != view::Tone::Plain).then(|| tone(given).into())
}

pub(crate) fn own(color: view::Color, instead: view::Tone) -> Paint {
    Paint::Picked { light: color.light, dark: color.dark.unwrap_or(color.light), instead: tone(instead) }
}

pub(crate) fn ink(tone: view::Tone, color: Option<view::Color>) -> Option<Paint> {
    color.map(|color| own(color, tone)).or_else(|| paint(tone))
}

pub(crate) fn pose(pose: view::Pose) -> Pose {
    Pose { opacity: pose.opacity, x: pose.x, y: pose.y }
}

pub(crate) fn course(motion: &view::Motion) -> Course {
    let usual = Course::default();
    Course {
        length: if motion.millis == 0 { usual.length } else { Duration::from_millis(motion.millis.into()) },
        wait: Duration::from_millis(motion.delay.into()),
        curve: match motion.curve {
            view::Curve::InOut => Curve::InOut,
            view::Curve::Linear => Curve::Linear,
            view::Curve::Bezier((x1, y1, x2, y2)) => Curve::Bezier([x1, y1, x2, y2]),
            _ => Curve::Out,
        },
    }
}

pub(crate) fn week_start(start: view::WeekStart) -> WeekStart {
    match start {
        view::WeekStart::Monday => WeekStart::Monday,
        view::WeekStart::Sunday => WeekStart::Sunday,
        _ => WeekStart::Monday,
    }
}

pub(crate) fn size(size: view::Size) -> Size {
    match size {
        view::Size::None => Size::None,
        view::Size::Xs => Size::Xs,
        view::Size::S => Size::S,
        view::Size::M => Size::M,
        view::Size::L => Size::L,
        view::Size::Xl => Size::Xl,
        _ => Size::M,
    }
}

pub(crate) fn radius(radius: view::Radius) -> Radius {
    match radius {
        view::Radius::Small => Radius::Small,
        view::Radius::Medium => Radius::Medium,
        view::Radius::Large => Radius::Large,
        view::Radius::Pill => Radius::Pill,
        _ => Radius::Small,
    }
}

pub(crate) fn fit(fit: view::Fit) -> Fit {
    match fit {
        view::Fit::Cover => Fit::Cover,
        view::Fit::Contain => Fit::Contain,
        _ => Fit::Contain,
    }
}

pub(crate) fn swatch(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    (digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit())).then(|| u32::from_str_radix(digits, 16).ok()).flatten()
}

pub(crate) fn icon(source: &view::IconSource, at: &At) -> IconSource {
    let unknown = || IconSource::Name(SharedString::default());
    match source {
        view::IconSource::Name(name) => IconSource::Name(name.clone().into()),
        view::IconSource::Emoji(emoji) => IconSource::Emoji(emoji.clone().into()),
        view::IconSource::Asset(path) if view::IconSource::is_svg(path) => at.svg(path).unwrap_or_else(unknown),
        view::IconSource::Asset(path) => at.picture(path).map_or_else(unknown, IconSource::Key),
        view::IconSource::FileType(ending) => IconSource::FileType(ending.clone().into()),
        view::IconSource::Swatch(color) => swatch(color).map_or_else(unknown, IconSource::Swatch),
        _ => unknown(),
    }
}

pub(crate) fn badge(kind: &view::BadgeKind) -> BadgeKind {
    match kind {
        view::BadgeKind::Text(text) => BadgeKind::Text(text.clone().into()),
        view::BadgeKind::Count(count) => BadgeKind::Count(*count),
        view::BadgeKind::Dot => BadgeKind::Dot,
        view::BadgeKind::Key(keys) => BadgeKind::Key(keys.clone().into()),
        _ => BadgeKind::Dot,
    }
}

pub(crate) fn span(span: &view::Span) -> Span {
    Span {
        text: span.text.clone().into(),
        bold: span.bold,
        mark: span.mark,
        link: span.link.clone().into(),
        paint: ink(span.tone, span.color),
    }
}

pub(crate) fn clock(clock: &view::Clock) -> Clock {
    let zone = |zone: &String| (!zone.is_empty()).then(|| SharedString::from(zone.clone()));
    match clock {
        view::Clock::Countdown(until) => Clock::Countdown(*until),
        view::Clock::Elapsed(from) => Clock::Elapsed(*from),
        view::Clock::Ago(at) => Clock::Ago(*at),
        view::Clock::At { at, zone: own, .. } => Clock::At { at: *at, zone: zone(own) },
        view::Clock::Now { zone: own, .. } => Clock::Now { zone: zone(own) },
        view::Clock::Held(millis) => Clock::Held(*millis),
        _ => Clock::Held(0),
    }
}

pub(crate) fn options(options: &[view::Opt], at: &At) -> Vec<Opt> {
    options
        .iter()
        .map(|option| Opt {
            id: option.id.clone().into(),
            label: option.label.clone().into(),
            hint: option.hint.clone().into(),
            icon: option.icon.as_ref().map(|source| icon(source, at)),
            group: option.group.clone().into(),
        })
        .collect()
}
