mod shape;

use std::{collections::VecDeque, rc::Rc, time::Duration};

use gpui::{App, Entity, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder, px};

use crate::{live::{Live, now_ms, wake_in}, theme::{Paint, Theme, Tone, unit}, words::Word};

use shape::{BAR, GAP};

const SILENCE: f64 = 0.004;
const RISE: f32 = 60.0;
const FALL: f32 = 170.0;
const LONGEST: u64 = 100;
const SAMPLE: f32 = 60.0;
const KEPT: usize = 400;
const STILL: f32 = 0.9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaveStyle {
    Bars(u8),
    Wave,
    Trace,
}

impl Default for WaveStyle {
    fn default() -> Self {
        Self::Bars(5)
    }
}

#[derive(Clone, Debug)]
pub enum Sound {
    Live(Entity<Live>),
    Levels(Rc<[f32]>),
}

#[derive(IntoElement)]
pub struct Waveform {
    id: gpui::ElementId,
    name: SharedString,
    sound: Sound,
    style: WaveStyle,
    paint: Paint,
    height: Option<f32>,
}

#[derive(Debug)]
struct Motion {
    at: u64,
    heard: Option<u64>,
    level: f32,
    seconds: f32,
    trace: VecDeque<f32>,
    along: f32,
    seen: bool,
}

impl Default for Motion {
    fn default() -> Self {
        Self { at: 0, heard: None, level: 0.0, seconds: 0.0, trace: VecDeque::new(), along: 0.0, seen: true }
    }
}

impl Motion {
    fn walk(&mut self, now: u64, peak: Option<f64>, patience: u64) -> Option<u64> {
        let peak = peak.filter(|peak| *peak > SILENCE).unwrap_or(0.0);
        if peak > 0.0 {
            if self.left(now, patience).is_none() {
                self.at = now;
            }
            self.heard = Some(now);
        }
        let left = self.left(now, patience);
        if left.is_none() {
            self.level = 0.0;
            self.at = now;
            return None;
        }
        let gone = now.saturating_sub(self.at).min(LONGEST) as f32;
        self.at = now;
        let target = shape::loudness(peak);
        self.level += (target - self.level) * (1.0 - (-gone / if target > self.level { RISE } else { FALL }).exp());
        self.seconds = (self.seconds + gone / 1000.0) % 3600.0;
        self.along += gone / SAMPLE;
        while self.along >= 1.0 {
            self.along -= 1.0;
            self.trace.push_back(self.level);
        }
        while self.trace.len() > KEPT {
            self.trace.pop_front();
        }
        left
    }

    fn left(&self, now: u64, patience: u64) -> Option<u64> {
        patience.checked_sub(now.saturating_sub(self.heard?)).filter(|left| *left > 0)
    }
}

impl Waveform {
    pub fn new(id: impl Into<gpui::ElementId>, name: impl Into<SharedString>, sound: Sound) -> Self {
        Self { id: id.into(), name: name.into(), sound, style: WaveStyle::default(), paint: Tone::Accent.into(), height: None }
    }

    pub fn live(id: impl Into<gpui::ElementId>, name: impl Into<SharedString>, live: Entity<Live>) -> Self {
        Self::new(id, name, Sound::Live(live))
    }

    pub fn levels(id: impl Into<gpui::ElementId>, name: impl Into<SharedString>, levels: impl IntoIterator<Item = f32>) -> Self {
        Self::new(id, name, Sound::Levels(levels.into_iter().map(|level| if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 }).collect())).style(WaveStyle::Trace)
    }

    pub fn style(mut self, style: WaveStyle) -> Self {
        self.style = style;
        self
    }

    pub fn paint(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = paint.into();
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height.clamp(6.0, 240.0));
        self
    }
}

impl RenderOnce for Waveform {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let color = theme.paint(self.paint);
        let scale = window.rem_size() / px(16.0);
        let tall = self.height.unwrap_or(match self.style {
            WaveStyle::Bars(_) => 16.0,
            WaveStyle::Trace => 24.0,
            WaveStyle::Wave => 40.0,
        });
        let still = cx.reduce_motion();
        let state = window.use_keyed_state((self.id.clone(), "motion"), cx, |_, _| Motion::default());
        let patience = theme.motion.quiet.as_millis() as u64;
        let (left, given) = match &self.sound {
            Sound::Levels(levels) => (None, Some(Rc::clone(levels))),
            Sound::Live(live) if live.read(cx).samples.is_some() => (None, live.read(cx).samples.clone()),
            Sound::Live(live) => {
                let (now, peak) = (now_ms(cx), live.read(cx).value);
                (state.update(cx, |state, _| state.walk(now, peak, patience)), None)
            }
        };
        let seen = state.read(cx).seen;
        let wait = left.filter(|_| seen).map(|left| if still { Duration::from_millis(left) } else { theme.motion.frame });
        wake_in((self.id.clone(), "frame"), wait, window, cx);
        let (level, seconds, trace, along) = {
            let state = state.read(cx);
            if still { (if left.is_some() { STILL } else { 0.0 }, 0.0, Vec::new(), 0.0) } else { (state.level, state.seconds, state.trace.iter().copied().collect(), state.along) }
        };
        let style = self.style;
        let picture = canvas(
            move |bounds, window, cx| {
                let shown = window.content_mask().bounds.intersects(&bounds);
                let before = state.update(cx, |state, _| std::mem::replace(&mut state.seen, shown));
                if shown && !before {
                    let state = state.clone();
                    cx.defer(move |cx| state.update(cx, |_, cx| cx.notify()));
                }
            },
            move |bounds, (), window, _| {
                let room = shape::room(bounds.size.width, scale);
                match (&given, style) {
                    (Some(levels), WaveStyle::Bars(count)) if count > 0 => shape::bars(&shape::fitted(levels, usize::from(count)), 0.0, color, scale, bounds, window),
                    (Some(levels), WaveStyle::Bars(_) | WaveStyle::Trace) => shape::bars(&shape::fitted(levels, room), 0.0, color, scale, bounds, window),
                    (Some(levels), WaveStyle::Wave) => shape::wave(levels.iter().copied().fold(0.0, f32::max), 0.0, color, scale, bounds, window),
                    (None, WaveStyle::Wave) => shape::wave(level, seconds, color, scale, bounds, window),
                    (None, WaveStyle::Trace) if !still => {
                        let blank = (room + 1).saturating_sub(trace.len());
                        let levels: Vec<_> = std::iter::repeat_n(0.0, blank).chain(trace.iter().copied().skip(trace.len().saturating_sub(room + 1))).collect();
                        shape::bars(&levels, along, color, scale, bounds, window);
                    }
                    (None, WaveStyle::Bars(count)) if count > 0 => shape::bars(&shape::bouncing(usize::from(count), seconds, level), 0.0, color, scale, bounds, window),
                    (None, _) => shape::bars(&shape::bouncing(room, seconds, level), 0.0, color, scale, bounds, window),
                }
            },
        )
        .size_full();
        let heard = left.is_some();
        let live = matches!(self.sound, Sound::Live(_));
        div()
            .id(self.id)
            .h(unit(tall))
            .when(self.style == WaveStyle::Trace, |made| made.overflow_hidden())
            .map(|made| match self.style {
                WaveStyle::Bars(count) if count > 0 => made.flex_none().w(unit(f32::from(count) * (BAR + GAP) - GAP)),
                _ => made.w_full().min_w_0(),
            })
            .when(!self.name.is_empty(), |made| made.role(Role::Image).aria_label(self.name).when(live, |made| made.aria_value(if heard { Word::SoundOn } else { Word::SoundOff }.shared(theme.lang))))
            .child(picture)
    }
}

#[cfg(test)]
mod tests;
