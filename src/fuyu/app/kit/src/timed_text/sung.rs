use std::{rc::Rc, time::Duration};

use gpui::{App, Hsla, InteractiveElement, IntoElement, ParentElement, Rems, RenderOnce, Role, SharedString, ShapedLine, StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder};

use crate::{
    live::{Live, now_ms, wake_in},
    theme::{Paint, Theme, Tone, unit},
};

use super::{
    Fill, SungLook,
    draw::{Lit, glow_of, paint_split},
    look::Cover,
    script::{self, TimedLine, normalize, sung, sweep},
};

pub(super) const FOLLOW_MARGIN: f32 = 24.0;
const DOTS: &str = "…";

#[derive(Clone, Debug, PartialEq)]
pub struct Sung {
    pub line: TimedLine,
    pub playhead: Live,
    pub fill: Fill,
    pub look: SungLook,
}

impl Sung {
    pub fn new(line: TimedLine, playhead: Live) -> Self {
        Self { line, playhead, fill: Fill::Smooth, look: SungLook::default() }
    }

    pub fn fill(mut self, fill: Fill) -> Self {
        self.fill = fill;
        self
    }

    pub fn look(mut self, look: SungLook) -> Self {
        self.look = look;
        self
    }

    pub fn text(&self) -> SharedString {
        if !self.line.text.is_empty() {
            self.line.text.clone()
        } else {
            self.line.words.iter().map(|word| word.text.as_ref()).collect::<String>().into()
        }
    }
}

#[derive(IntoElement)]
pub struct SungText {
    id: gpui::ElementId,
    name: SharedString,
    sung: Sung,
    paint: Paint,
    max_width: Option<Rems>,
}

impl SungText {
    pub fn new(id: impl Into<gpui::ElementId>, sung: Sung) -> Self {
        Self { id: id.into(), name: SharedString::default(), sung, paint: Tone::Plain.into(), max_width: None }
    }

    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    pub fn paint(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = paint.into();
        self
    }

    pub fn max_width(mut self, width: Rems) -> Self {
        self.max_width = Some(width);
        self
    }
}

struct State {
    seen: bool,
    scroll: Option<(f64, f64)>,
}

impl Default for State {
    fn default() -> Self {
        Self { seen: true, scroll: None }
    }
}

enum Prepared {
    Full { bright: ShapedLine, dim: ShapedLine, glow: Option<ShapedLine>, scroll: Option<(f64, f64)> },
    Truncated { bright: ShapedLine, dim: ShapedLine, glow: Option<ShapedLine>, cut: usize },
}

pub(super) fn effective_lit(fill: Fill, reduce_motion: bool) -> Lit {
    match fill {
        Fill::Whole => Lit::Whole,
        Fill::Words => Lit::Words,
        Fill::Smooth if reduce_motion => Lit::Words,
        Fill::Smooth => Lit::Smooth,
    }
}

pub(super) fn lit_at(line_from: u64, words: &[script::Sung], position: Option<f64>, lit: Lit, whole: f32, edge: impl Fn(usize) -> f32) -> f32 {
    let Some(place) = position else {
        return 0.0;
    };
    if words.is_empty() {
        return 0.0;
    }
    match lit {
        Lit::Whole => {
            if place >= line_from as f64 {
                whole
            } else {
                0.0
            }
        }
        Lit::Smooth | Lit::Words => {
            let current = sweep(words, place);
            if !current.started {
                return 0.0;
            }
            let range = words[current.word].range.clone();
            let (start, end) = (edge(range.start), edge(range.end));
            match lit {
                Lit::Smooth => start + (end - start) * current.share,
                Lit::Words => end,
                Lit::Whole => whole,
            }
        }
    }
}

pub(super) fn lit_bytes(line_from: u64, words: &[script::Sung], position: Option<f64>, lit: Lit, len: usize) -> usize {
    let Some(place) = position else {
        return 0;
    };
    if words.is_empty() {
        return 0;
    }
    match lit {
        Lit::Whole => {
            if place >= line_from as f64 {
                len
            } else {
                0
            }
        }
        Lit::Words | Lit::Smooth => {
            let current = sweep(words, place);
            if current.started { words[current.word].range.end } else { 0 }
        }
    }
}

pub(super) fn scroll_window(words: &[script::Sung], whole: f32, room: f32, margin: f32, edge: impl Fn(usize) -> f32) -> Option<(f64, f64)> {
    if whole <= room + 1.0 || words.is_empty() {
        return None;
    }
    let trigger = (room - margin).max(0.0);
    let end = words.last()?.until as f64;
    if words.len() == 1 {
        let first = &words[0];
        let share = (f64::from(trigger) / f64::from(whole)).clamp(0.0, 1.0);
        let from = first.from as f64 + first.until.saturating_sub(first.from) as f64 * share;
        return Some((from, end.max(from + 1.0)));
    }
    let first = words.iter().find(|word| edge(word.range.end) > trigger)?;
    let from = first.from as f64;
    Some((from, end.max(from + 1.0)))
}

pub(super) fn scroll_shift(window: Option<(f64, f64)>, position: Option<f64>, whole: f32, room: f32, reduce_motion: bool) -> f32 {
    if reduce_motion {
        return 0.0;
    }
    let (Some((from, to)), Some(place)) = (window, position) else {
        return 0.0;
    };
    let most = (whole - room).max(0.0);
    if most <= 1.0 || place <= from {
        return 0.0;
    }
    let share = ((place - from) / (to - from).max(1.0)).clamp(0.0, 1.0) as f32;
    most * share
}

pub(super) fn truncate_cut(text: &str, max_width: f32, edge: impl Fn(usize) -> f32) -> usize {
    let mut best = 0;
    for (at, letter) in text.char_indices() {
        let end = at + letter.len_utf8();
        if edge(end) <= max_width {
            best = end;
        } else {
            break;
        }
    }
    best
}

#[allow(clippy::too_many_arguments)]
pub(super) fn next_wait(
    line_from: u64,
    words: &[script::Sung],
    position: Option<f64>,
    rate: f64,
    lit: Lit,
    scroll: Option<(f64, f64)>,
    seen: bool,
    reduce_motion: bool,
    frame: Duration,
) -> Option<Duration> {
    if !seen || rate <= 0.0 || !rate.is_finite() || words.is_empty() {
        return None;
    }
    let place = position?;
    let until = |then: f64| Duration::from_secs_f64(((then - place) / rate).clamp(1.0, 86_400_000.0) / 1000.0);
    let light = match lit {
        Lit::Whole => (place < line_from as f64).then(|| until(line_from as f64)),
        Lit::Words => {
            let current = sweep(words, place);
            if !current.started {
                words.first().map(|word| until(word.from as f64))
            } else {
                current.next.map(|next| until(next as f64))
            }
        }
        Lit::Smooth => {
            let current = sweep(words, place);
            if !current.started {
                words.first().map(|word| until(word.from as f64))
            } else if current.share < 1.0 {
                Some(frame)
            } else {
                current.next.map(|next| until(next as f64))
            }
        }
    };
    let move_wait = if reduce_motion {
        None
    } else {
        scroll.and_then(|(from, to)| {
            if place < from {
                Some(until(from))
            } else if place < to {
                Some(frame)
            } else {
                None
            }
        })
    };
    [light, move_wait].into_iter().flatten().min()
}

impl RenderOnce for SungText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut line = self.sung.line;
        normalize(&mut line);
        let text: SharedString = line.text.replace(['\n', '\r'], " ").into();
        line.text = text.clone();
        let line_from = line.from;
        let words: Rc<[script::Sung]> = sung(&line, None).into();
        let theme = Theme::of(cx);
        let still = cx.reduce_motion();
        let now = now_ms(cx);
        let position = self.sung.playhead.at(now);
        let rate = self.sung.playhead.pace.map_or(0.0, |pace| pace.rate);
        let lit = effective_lit(self.sung.fill, still);
        let state = window.use_keyed_state((self.id.clone(), "sung"), cx, |_, _| State::default());
        let (seen, scroll) = {
            let state = state.read(cx);
            (state.seen, state.scroll)
        };
        let wait = next_wait(line_from, &words, position, rate, lit, scroll, seen, still, theme.motion.frame);
        wake_in((self.id.clone(), "wake"), wait, window, cx);

        let look = self.sung.look;
        let cover = window.use_keyed_state((self.id.clone(), "cover"), cx, |_, _| Cover::default());
        let reader = window.current_view();
        let bright_color = cover.update(cx, |cover, cx| look.bright(self.paint, &theme, cover, reader, cx));
        let dim_color = look.faint(&theme);
        let glow_color = look.glow.then(|| glow_of(bright_color));
        let follow = !look.no_follow;
        let prepaint_text = text.clone();
        let paint_text = text.clone();
        let prepaint_words = Rc::clone(&words);
        let paint_words = Rc::clone(&words);
        let picture = canvas(
            move |bounds, window, cx| {
                let shown = window.content_mask().bounds.intersects(&bounds);
                let style = window.text_style();
                let font_size = style.font_size.to_pixels(window.rem_size());
                let shape = |words: SharedString, color: Hsla, window: &Window| {
                    let mut run = style.to_run(words.len());
                    run.color = color;
                    window.text_system().shape_line(words, font_size, &[run], None)
                };
                let bright = shape(prepaint_text.clone(), bright_color, window);
                let whole = f32::from(bright.width());
                let room = f32::from(bounds.size.width);
                let margin = f32::from(unit(FOLLOW_MARGIN).to_pixels(window.rem_size()));
                let scroll_now = if still || !follow { None } else { scroll_window(&prepaint_words, whole, room, margin, |at| f32::from(bright.x_for_index(at))) };
                let changed = state.update(cx, |state, _| {
                    let woke = shown && !state.seen;
                    let moved = state.scroll != scroll_now;
                    state.seen = shown;
                    state.scroll = scroll_now;
                    woke || moved
                });
                if changed {
                    let state = state.clone();
                    cx.defer(move |cx| state.update(cx, |_, cx| cx.notify()));
                }
                if (still || !follow) && whole > room + 1.0 {
                    let dots = shape(SharedString::from(DOTS), bright_color, window);
                    let limit = (room - f32::from(dots.width())).max(0.0);
                    let mut cut = truncate_cut(&prepaint_text, limit, |at| f32::from(bright.x_for_index(at)));
                    let mut short: SharedString = format!("{}{DOTS}", &prepaint_text[..cut]).into();
                    let mut bright_short = shape(short.clone(), bright_color, window);
                    if let Some((prev, _)) = (cut > 0 && f32::from(bright_short.width()) > room).then(|| prepaint_text[..cut].char_indices().next_back()).flatten() {
                        cut = prev;
                        short = format!("{}{DOTS}", &prepaint_text[..cut]).into();
                        bright_short = shape(short.clone(), bright_color, window);
                    }
                    let glow = glow_color.map(|color| shape(short.clone(), color, window));
                    let dim_short = shape(short, dim_color, window);
                    Prepared::Truncated { bright: bright_short, dim: dim_short, glow, cut }
                } else {
                    let dim = shape(prepaint_text.clone(), dim_color, window);
                    let glow = glow_color.map(|color| shape(prepaint_text.clone(), color, window));
                    Prepared::Full { bright, dim, glow, scroll: scroll_now }
                }
            },
            move |bounds, prepared, window, cx| match prepared {
                Prepared::Truncated { bright, dim, glow, cut } => {
                    let bytes = lit_bytes(line_from, &paint_words, position, lit, paint_text.len());
                    let border = if bytes == 0 {
                        0.0
                    } else if bytes <= cut {
                        f32::from(bright.x_for_index(bytes))
                    } else {
                        f32::from(bright.width())
                    };
                    paint_split(bounds, 0.0, border, (&bright, &dim, glow.as_ref()), window, cx);
                }
                Prepared::Full { bright, dim, glow, scroll } => {
                    let whole = f32::from(bright.width());
                    let room = f32::from(bounds.size.width);
                    let until = lit_at(line_from, &paint_words, position, lit, whole, |at| f32::from(bright.x_for_index(at)));
                    let shift = scroll_shift(scroll, position, whole, room, still);
                    let left = -shift;
                    paint_split(bounds, left, left + until, (&bright, &dim, glow.as_ref()), window, cx);
                }
            },
        )
        .absolute()
        .inset_0();

        div()
            .id(self.id)
            .relative()
            .min_w_0()
            .overflow_hidden()
            .when_some(self.max_width, |made, width| made.max_w(width))
            .when(!self.name.is_empty(), |made| made.role(Role::Label).aria_label(self.name).aria_value(text.clone()))
            .child(div().whitespace_nowrap().opacity(0.0).child(text))
            .child(picture)
    }
}
