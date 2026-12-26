use super::{
    room::{
        BarRoom, MAX_STRIP_PERCENT, MAX_TEXT_WIDTH, MIN_FIXED_WIDTH, MIN_STRIP_PERCENT,
        MIN_TEXT_WIDTH, STAGE_WIDTH, WidthMode,
    },
    text::text_units,
};
use crate::number::{positive, round_half_up};

pub const MIN_BARE_WIDTH: f64 = 72.0;
pub const MAX_NOTICE_WIDTH: f64 = 460.0;
const MIN_TEXT_UNITS: f64 = 2.0;
const MAX_TEXT_UNITS: f64 = 12.0;
const NOTICE_UNIT_WIDTH: f64 = 13.5;
const NOTICE_EXTRA_WIDTH: f64 = 180.0;
const CENTER_GAP: f64 = 6.0;
const MAX_NUDGE: u8 = 4;

pub fn mode_width(
    mode: WidthMode,
    fixed_width: f64,
    strip_percent: f64,
    room: &BarRoom,
    cap: f64,
) -> Option<f64> {
    match mode {
        WidthMode::Auto => None,
        WidthMode::Fixed => Some(round_half_up(fixed_width).max(MIN_FIXED_WIDTH).min(cap)),
        WidthMode::Strip => {
            let scale = positive(Some(room.scale), 1.0);
            let percent = round_half_up(strip_percent).clamp(MIN_STRIP_PERCENT, MAX_STRIP_PERCENT);
            let full = ((room.screen_width.max(STAGE_WIDTH) - 4.0) / scale).floor();
            let target = if percent >= 99.0 {
                full
            } else {
                round_half_up(full * percent / 100.0).max(MIN_FIXED_WIDTH)
            };
            Some(target.min(cap))
        }
    }
}

pub fn text_width(text: &str, extra: f64, width_extra: f64) -> f64 {
    let units = text_units(text).clamp(MIN_TEXT_UNITS, MAX_TEXT_UNITS);
    let progress = (units - MIN_TEXT_UNITS) / (MAX_TEXT_UNITS - MIN_TEXT_UNITS);
    let width = round_half_up(
        MIN_TEXT_WIDTH + progress * (MAX_TEXT_WIDTH - MIN_TEXT_WIDTH) + extra.max(0.0),
    );
    width.min(MAX_TEXT_WIDTH) + round_half_up(width_extra)
}

pub fn notice_width(text: &str, chrome: f64, width_extra: f64) -> f64 {
    let width = round_half_up(text_units(text) * NOTICE_UNIT_WIDTH + chrome.max(0.0));
    width.clamp(MIN_TEXT_WIDTH, MAX_NOTICE_WIDTH) + round_half_up(width_extra)
}

pub fn bare_width(content: f64, width_extra: f64) -> f64 {
    (content.ceil() + round_half_up(width_extra).max(0.0)).max(MIN_BARE_WIDTH)
}

pub fn align_width(width: f64, stage_width: f64, pixel_ratio: f64, min: f64, max: f64) -> f64 {
    let aligned = |candidate: f64| {
        let left = (stage_width - candidate) / 2.0 * pixel_ratio;
        (left - left.round()).abs() < 0.001
    };
    (0..=MAX_NUDGE)
        .flat_map(|nudge| [width - f64::from(nudge), width + f64::from(nudge)])
        .find(|candidate| (min..=max).contains(candidate) && aligned(*candidate))
        .unwrap_or(width)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MainLine<'a> {
    pub measure: Option<&'a str>,
    pub extra: f64,
    pub beside_center: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarWidth<'a> {
    pub line: Option<MainLine<'a>>,
    pub notice: Option<&'a str>,
    pub title: Option<&'a str>,
    pub peeking: bool,
    pub alerted: bool,
    pub overflow_held: bool,
    pub center: Option<f64>,
    pub side: f64,
    pub items: f64,
    pub content: f64,
    pub mode: WidthMode,
    pub fixed_width: f64,
    pub strip_percent: f64,
    pub room: BarRoom,
    pub stage_width: f64,
    pub pixel_ratio: f64,
}

impl Default for BarWidth<'_> {
    fn default() -> Self {
        Self {
            line: None,
            notice: None,
            title: None,
            peeking: false,
            alerted: false,
            overflow_held: false,
            center: None,
            side: 0.0,
            items: 0.0,
            content: 0.0,
            mode: WidthMode::Auto,
            fixed_width: 480.0,
            strip_percent: 85.0,
            room: BarRoom::default(),
            stage_width: STAGE_WIDTH,
            pixel_ratio: 1.0,
        }
    }
}

pub fn bar_width(input: &BarWidth) -> f64 {
    let extra = input.room.width_extra;
    let cap = input.room.cap(input.mode);
    let floor = MIN_TEXT_WIDTH + extra;
    let align =
        |width, min, max| align_width(width, input.stage_width, input.pixel_ratio, min, max);
    if let Some(width) = mode_width(
        input.mode,
        input.fixed_width,
        input.strip_percent,
        &input.room,
        cap,
    ) {
        return align(width, width, cap);
    }
    if let Some(notice) = input.notice {
        let width = notice_width(notice, input.side + NOTICE_EXTRA_WIDTH, extra) + input.items;
        return align(width.min(cap), floor, cap);
    }
    let text = match input.line {
        Some(MainLine {
            measure: Some(measure),
            ..
        }) => measure,
        _ => input.title.unwrap_or(""),
    };
    let bare = text.is_empty()
        && input.content > 0.0
        && !input.peeking
        && !input.alerted
        && !input.overflow_held
        && input.line.is_none();
    if bare {
        let width = bare_width(input.content, extra).min(cap);
        return align(width, width, cap);
    }
    let center = match (input.center, input.line) {
        (Some(center), Some(line)) if line.beside_center => center + CENTER_GAP,
        (Some(center), _) if text.is_empty() && !input.peeking => center,
        _ => 0.0,
    };
    let line_extra = input.line.map_or(0.0, |line| line.extra);
    let width = text_width(text, input.side + line_extra + center, extra);
    if input.items > 0.0 {
        align((width + input.items).min(cap), floor, cap)
    } else {
        align(width.min(cap), floor, cap.min(MAX_TEXT_WIDTH + extra))
    }
}
