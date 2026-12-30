mod draw;
mod look;
mod script;
mod sung;

use std::{rc::Rc, time::Duration};

use gpui::{AnyElement, App, Entity, Hsla, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, RenderOnce, Role, ScrollDelta, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder, px};

use crate::{reach::Reached, control::{Choose, Cut, Edged, Lettered, Outlined, Ring, by_keyboard, plain_key}, live::{Live, now_ms, wake_in}, theme::{Paint, Radius, Size, Theme, Tone, ease_out, lively, unit}, words::Word};

use draw::{Lit, Singing, singing};
use look::Cover;
pub use look::{SungLook, cover_color};
pub use script::{Sight, TimedLine, TimedLines, TimedNow, TimedWord};
use script::{sung, sweep};
pub use sung::{Sung, SungText};

const NOTES: u64 = 3;
const NOTE: &str = "♪";
const ROW_GAP: f32 = 6.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimedStyle {
    #[default]
    Line,
    Rows(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    #[default]
    Smooth,
    Words,
    Whole,
}

#[derive(IntoElement)]
pub struct TimedText {
    id: gpui::ElementId,
    name: SharedString,
    lines: TimedLines,
    live: Entity<Live>,
    offset: i64,
    style: TimedStyle,
    fill: Fill,
    even: bool,
    size: Size,
    paint: Paint,
    look: SungLook,
    center: bool,
    translated: bool,
    lead: SharedString,
    on_now: Option<Choose<TimedNow>>,
    on_pick: Option<Choose<u64>>,
}

struct Motion {
    told: Option<TimedNow>,
    seen: bool,
    over: bool,
    from: f32,
    to: Option<f32>,
    since: u64,
    browse: Option<(f32, u64)>,
}

impl Default for Motion {
    fn default() -> Self {
        Self { told: None, seen: true, over: false, from: 0.0, to: None, since: 0, browse: None }
    }
}

impl Motion {
    fn center(&self, now: u64, lasts: u64) -> (f32, bool) {
        let to = self.to.unwrap_or(self.from);
        let gone = now.saturating_sub(self.since);
        if gone >= lasts || self.from == to {
            return (to, false);
        }
        (self.from + (to - self.from) * ease_out(gone as f32 / lasts.max(1) as f32), true)
    }

    fn aim(&mut self, to: f32, now: u64, lasts: u64, rows: f32) {
        if self.to == Some(to) {
            return;
        }
        let from = if self.to.is_some() { self.center(now, lasts).0 } else { to };
        self.from = from.clamp(to - rows, to + rows);
        self.to = Some(to);
        self.since = now;
    }
}

impl TimedText {
    pub fn new(id: impl Into<gpui::ElementId>, name: impl Into<SharedString>, lines: TimedLines, live: Entity<Live>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            lines,
            live,
            offset: 0,
            style: TimedStyle::Line,
            fill: Fill::Smooth,
            even: false,
            size: Size::M,
            paint: Tone::Plain.into(),
            look: SungLook::default(),
            center: false,
            translated: true,
            lead: SharedString::default(),
            on_now: None,
            on_pick: None,
        }
    }

    pub fn offset(mut self, millis: i64) -> Self {
        self.offset = millis;
        self
    }

    pub fn style(mut self, style: TimedStyle) -> Self {
        self.style = style;
        self
    }

    pub fn fill(mut self, fill: Fill) -> Self {
        self.fill = fill;
        self
    }

    pub fn even(mut self, even: bool) -> Self {
        self.even = even;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn paint(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = paint.into();
        self
    }

    pub fn look(mut self, look: SungLook) -> Self {
        self.look = look;
        self
    }

    pub fn center(mut self, center: bool) -> Self {
        self.center = center;
        self
    }

    pub fn translated(mut self, translated: bool) -> Self {
        self.translated = translated;
        self
    }

    pub fn lead(mut self, lead: impl Into<SharedString>) -> Self {
        self.lead = lead.into();
        self
    }

    pub fn on_now(mut self, tell: impl Fn(TimedNow, &mut Window, &mut App) + 'static) -> Self {
        self.on_now = Some(Rc::new(tell));
        self
    }

    pub fn on_pick(mut self, pick: impl Fn(u64, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(pick));
        self
    }

    fn sung(&self, at: usize, position: f64, still: bool, lit_paint: Hsla, theme: &Theme) -> Option<Singing> {
        let line = self.lines.get(at)?;
        let words: Rc<[_]> = sung(line, self.lines.get(at + 1).map(|next| next.from)).into();
        let lit = match self.fill {
            Fill::Whole => Lit::Whole,
            _ if line.words.is_empty() && !self.even => Lit::Whole,
            Fill::Smooth if !still => Lit::Smooth,
            _ if line.words.is_empty() => Lit::Whole,
            _ => Lit::Words,
        };
        Some(Singing { text: line.text.replace(['\n', '\r'], " ").into(), sweep: sweep(&words, position), words, lit, steps: still, bright: lit_paint, dim: self.look.faint(theme), center: self.center, glow: self.look.glow, follow: !self.look.no_follow })
    }

    fn notes(&self, on: u64, theme: &Theme) -> AnyElement {
        let bright = theme.paint(self.paint);
        div().size_full().flex().items_center().when(self.center, |made| made.justify_center()).gap(theme.space(Size::S)).children((0..NOTES).map(|at| div().text_color(if at < on { bright } else { theme.colors.faint }).child(NOTE))).into_any_element()
    }

    fn quiet(&self, now: TimedNow, on: u64, theme: &Theme) -> AnyElement {
        if self.lead.is_empty() || now == TimedNow::Gap {
            return self.notes(on, theme);
        }
        div().size_full().cut().when(self.center, |made| made.text_center()).text_color(theme.colors.dim).child(self.lead.clone()).into_any_element()
    }

    fn side(&self, text: SharedString, theme: &Theme) -> gpui::Div {
        div().h(theme.line_height(self.under())).cut().sized(theme, self.under()).when(self.center, |made| made.text_center()).text_color(theme.colors.dim).child(text)
    }

    fn under(&self) -> Size {
        match self.size {
            Size::Xl => Size::L,
            Size::L => Size::M,
            _ => Size::Xs,
        }
    }
}

#[derive(Clone)]
struct Hand {
    state: Entity<Motion>,
    lines: TimedLines,
    pick: Choose<u64>,
    now: f32,
}

impl Hand {
    fn browse(&self, by: f32, whole: bool, cx: &mut App) {
        let (last, patience) = (self.lines.len().saturating_sub(1) as f32, Theme::of(cx).motion.confirm.as_millis() as u64);
        let until = now_ms(cx) + patience;
        self.state.update(cx, |state, cx| {
            let from = state.browse.map_or(self.now, |browse| browse.0);
            let to = if whole { (from + by).round() } else { from + by };
            state.browse = Some((to.clamp(0.0, last), until));
            cx.notify();
        });
    }

    fn stop(&self, cx: &mut App) {
        self.state.update(cx, |state, cx| {
            state.browse = None;
            cx.notify();
        });
    }

    fn pick(&self, at: usize, window: &mut Window, cx: &mut App) {
        if let Some(line) = self.lines.get(at) {
            self.stop(cx);
            (self.pick)(line.from, window, cx);
        }
    }
}

impl RenderOnce for TimedText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let still = cx.reduce_motion();
        let now = now_ms(cx);
        let state = window.use_keyed_state((self.id.clone(), "motion"), cx, |_, _| Motion::default());
        let cover = window.use_keyed_state((self.id.clone(), "cover"), cx, |_, _| Cover::default());
        let reader = window.current_view();
        let lit_paint = cover.update(cx, |cover, cx| self.look.bright(self.paint, &theme, cover, reader, cx));
        let (value, rate) = {
            let live = self.live.read(cx);
            (live.at(now), live.pace.map_or(0.0, |pace| pace.rate))
        };
        let position = value.map(|value| value - self.offset as f64);
        let sight = self.lines.at(position.unwrap_or(-1.0));
        if state.read(cx).told != Some(sight.now) {
            state.update(cx, |state, _| state.told = Some(sight.now));
            if let Some(tell) = self.on_now.clone() {
                window.defer(cx, move |window, cx| tell(sight.now, window, cx));
            }
        }
        let place = position.unwrap_or(0.0);
        let singing_at = match sight.now {
            TimedNow::Line(at) => Some(at),
            _ => None,
        };
        let current = singing_at.and_then(|at| self.sung(at, place, still, lit_paint, &theme));

        let quiet = !sight.now.has_words();
        let (on, note_next) = match sight.next.filter(|next| quiet && *next > sight.since) {
            Some(next) => {
                let part = (next - sight.since) as f64 / NOTES as f64;
                let on = ((place - sight.since as f64).max(0.0) / part).floor().min(NOTES as f64 - 1.0) as u64;
                (on + 1, Some(sight.since as f64 + part * (on + 1) as f64))
            }
            None => (0, None),
        };
        let mut due: Vec<Duration> = Vec::new();
        let (seen, over) = {
            let state = state.read(cx);
            (state.seen, state.over)
        };
        if rate > 0.0 && position.is_some() {
            let until = |then: f64| Duration::from_secs_f64(((then - place) / rate).clamp(1.0, 86_400_000.0) / 1000.0);
            due.extend(sight.next.map(|next| until(next as f64)));
            if seen {
                due.extend(note_next.map(until));
                if let Some(one) = &current {
                    let going = one.sweep.share < 1.0 && one.words.get(one.sweep.word).is_some_and(|word| word.from as f64 <= place);
                    if going && !still && (one.lit == Lit::Smooth || over) {
                        due.push(theme.motion.frame);
                    } else if one.lit != Lit::Whole || over {
                        due.extend(one.sweep.next.map(|next| until(next as f64)));
                    }
                }
            }
        }

        let tall = theme.line_height(self.size);
        let below = theme.line_height(self.under());
        let watch = {
            let state = state.clone();
            canvas(
                move |bounds, window, cx| {
                    let shown = window.content_mask().bounds.intersects(&bounds);
                    let before = state.update(cx, |state, _| std::mem::replace(&mut state.seen, shown));
                    if shown && !before {
                        cx.defer(move |cx| state.update(cx, |_, cx| cx.notify()));
                    }
                },
                |_, (), _, _| {},
            )
            .absolute()
            .size_full()
        };
        let translation = |at: usize| self.lines.get(at).map(|line| line.translation.clone()).filter(|words| self.translated && !words.is_empty());
        let said: SharedString = match sight.now {
            TimedNow::Line(at) => {
                let text = self.lines.get(at).map(|line| line.text.clone()).unwrap_or_default();
                translation(at).map_or_else(|| text.clone(), |words| format!("{text} {words}").into())
            }
            TimedNow::Gap => Word::Interlude.shared(theme.lang),
            TimedNow::Before | TimedNow::Over if !self.lead.is_empty() => self.lead.clone(),
            TimedNow::Before | TimedNow::Over => Word::NoWordsNow.shared(theme.lang),
        };
        let base = div().id(self.id.clone()).relative().w_full().min_w_0().sized(&theme, self.size).child(watch);

        let TimedStyle::Rows(rows) = self.style else {
            wake_in((self.id.clone(), "wake"), due.into_iter().min(), window, cx);
            let shown = match (sight.now, current) {
                (TimedNow::Line(_), Some(one)) => singing(one, state),
                (now, _) => self.quiet(now, on, &theme),
            };
            let extra = match sight.now {
                TimedNow::Line(at) => translation(at),
                _ => None,
            };
            let room = self.translated && self.lines.translated();
            return base.role(Role::Label).aria_label(self.name.clone()).aria_value(said).child(div().h(tall).w_full().overflow_hidden().child(shown)).when(room, |made| made.child(self.side(extra.unwrap_or_default(), &theme))).into_any_element();
        };

        let rows = f32::from(rows.clamp(1, 21));
        let lasts = if still { 0 } else { theme.motion.medium.as_millis() as u64 };
        let target = sight.row.map_or(-1.0, |row| row as f32);
        let (center, browsing) = state.update(cx, |state, _| {
            state.browse = state.browse.filter(|(_, until)| *until > now);
            state.aim(state.browse.map_or(target, |browse| browse.0), now, lasts, rows);
            let (center, gliding) = state.center(now, lasts);
            if gliding && state.seen {
                due.push(theme.motion.frame);
            }
            due.extend(state.browse.map(|(_, until)| Duration::from_millis(until - now)));
            (center, state.browse.map(|browse| browse.0))
        });
        wake_in((self.id.clone(), "wake"), due.into_iter().min(), window, cx);
        let scale = window.rem_size();
        let worded = self.translated && self.lines.translated();
        let pitch = tall.to_pixels(scale) + if worded { below.to_pixels(scale) } else { px(0.0) } + unit(ROW_GAP).to_pixels(scale);
        let half = rows / 2.0 + 0.5;
        let first = (center - half).floor().max(-1.0) as i64;
        let last = ((center + half).ceil() as i64).min(self.lines.len() as i64 - 1);
        let hand = self.on_pick.clone().map(|pick| Hand { state: state.clone(), lines: self.lines.clone(), pick, now: target.max(0.0) });
        let focus = window.use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| cx.focus_handle()).read(cx).clone();
        let ringed = by_keyboard(&focus, window);
        let cursor = browsing.map(|at| at.round() as usize);
        let mut current = current;
        let list: Vec<_> = (first..=last)
            .map(|at| {
                let top = pitch * (at as f32 - center + (rows - 1.0) / 2.0);
                let far = (at as f32 - center).abs();
                let place = div().absolute().left_0().right_0().top(top).h(pitch).opacity((rows / 2.0 + 0.5 - far).clamp(0.0, 1.0));
                let Ok(row) = usize::try_from(at) else {
                    return place.when(sight.now == TimedNow::Before, |made| made.child(div().h(tall).child(self.quiet(sight.now, on, &theme)))).into_any_element();
                };
                let Some(line) = self.lines.get(row) else { return place.into_any_element() };
                let active = sight.row == Some(row);
                let blank = line.text.trim().is_empty();
                let resting = active && (blank || sight.now == TimedNow::Gap);
                let text = if resting {
                    self.notes(on, &theme)
                } else if let Some(one) = current.take_if(|_| singing_at == Some(row)) {
                    singing(one, state.clone())
                } else {
                    div().cut().when(self.center, |made| made.text_center()).text_color(theme.colors.faint).child(if blank { NOTE.into() } else { line.text.clone() }).into_any_element()
                };
                let extra = translation(row).filter(|_| worded);
                let label = match &extra {
                    Some(words) => format!("{} {words}", line.text).into(),
                    None if blank => Word::Interlude.shared(theme.lang),
                    None => line.text.clone(),
                };
                let body = div().id(("line", row)).aria_label(label).aria_selected(active).aria_position_in_set(row + 1).aria_size_of_set(self.lines.len()).rounded(theme.radius(Radius::Small)).child(div().h(tall).overflow_hidden().child(text)).children(extra.filter(|_| !resting).map(|words| self.side(words, &theme).when(!active, |made| made.text_color(theme.colors.faint))));
                let body = match hand.clone().filter(|_| !blank) {
                    Some(hand) => {
                        let (hover, edge) = (theme.colors.hover, theme.colors.edge_over);
                        body.role(Role::Button).cursor_pointer().hover(move |style| style.bg(hover).edged(edge)).when(cursor == Some(row), |made| made.bg(hover)).chosen(cursor == Some(row), &theme).on_activate(move |_, window, cx| {
                            cx.stop_propagation();
                            hand.pick(row, window, cx);
                        })
                    }
                    None => body.role(Role::ListItem),
                };
                place.child(body).into_any_element()
            })
            .collect();
        base.role(Role::List)
            .aria_label(self.name.clone())
            .aria_value(said)
            .h(pitch * rows)
            .overflow_hidden()
            .children(list)
            .when_some(hand, |made, hand| {
                let (wheel, held) = (hand.clone(), focus.clone());
                made.track_focus(&focus.tab_stop(lively(cx)))
                    .rounded(theme.radius(Radius::Small))
                    .ring_when(ringed, &theme)
                    .on_scroll(move |event, _, cx| {
                        let by = match event.delta {
                            ScrollDelta::Lines(lines) => -lines.y,
                            ScrollDelta::Pixels(pixels) => -(pixels.y / pitch),
                        };
                        if by != 0.0 {
                            cx.stop_propagation();
                            wheel.browse(by, false, cx);
                        }
                    })
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        let Some(key) = plain_key(event).filter(|_| held.is_focused(window)) else { return };
                        match (key, cursor) {
                            ("up", _) => hand.browse(-1.0, true, cx),
                            ("down", _) => hand.browse(1.0, true, cx),
                            ("pageup", _) => hand.browse(-rows, true, cx),
                            ("pagedown", _) => hand.browse(rows, true, cx),
                            ("enter" | "space", Some(at)) => hand.pick(at, window, cx),
                            ("escape", Some(_)) => hand.stop(cx),
                            _ => return,
                        }
                        cx.stop_propagation();
                    })
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
