use std::{rc::Rc, time::Duration};

use gpui::{AccessibleAction, App, Bounds, Context, Entity, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, RenderOnce, Role, ScrollDelta, SharedString, StatefulInteractiveElement, Styled, Task, Window, canvas, div, prelude::FluentBuilder, relative};

use crate::{DragOut, control::{Choose, FADED, Lettered, Outlined, even_digits, plain_key, ring_width}, input::number_text, live::{FEWEST, Live, MOST, now_ms, wake_in}, popup::watch_bounds, shortcut::{EditorFocus, editor_focus}, theme::{Size, Theme, lively, unit}, time_text::clock::length};

const THUMB: f32 = 14.0;
const TRACK: f32 = 5.0;
const SECOND: f64 = 1000.0;
const PLACES: f64 = 400.0;

#[derive(IntoElement)]
pub struct Slider {
    id: gpui::ElementId,
    name: SharedString,
    range: Range,
    value: f64,
    bound: Option<Entity<Live>>,
    unit: SharedString,
    reading: bool,
    wheel: bool,
    wheel_step: Option<f64>,
    clock: bool,
    runs: Option<(u64, f64)>,
    disabled: bool,
    on_move: Option<Choose<f64>>,
    on_change: Option<Choose<f64>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Range {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

impl Range {
    pub fn snap(&self, value: f64) -> f64 {
        if !value.is_finite() || self.max <= self.min {
            return self.min;
        }
        let value = if self.step > 0.0 { self.min + ((value - self.min) / self.step).round() * self.step } else { value };
        ((value * 1e6).round() / 1e6).clamp(self.min, self.max)
    }

    pub fn share(&self, value: f64) -> f32 {
        if self.max <= self.min { 0.0 } else { ((value - self.min) / (self.max - self.min)).clamp(0.0, 1.0) as f32 }
    }

    fn at(&self, share: f32) -> f64 {
        self.snap(self.min + f64::from(share.clamp(0.0, 1.0)) * (self.max - self.min))
    }

    fn step(&self) -> f64 {
        if self.step > 0.0 { self.step } else { (self.max - self.min) / 100.0 }
    }
}

fn next_look(range: &Range, now: f64, rate: f64, clock: bool) -> Option<Duration> {
    let place = (range.max - range.min) / PLACES / rate;
    let wait = if clock { place.min((SECOND - now.rem_euclid(SECOND)) / rate) } else { place };
    let left = (range.max - now) / rate;
    Duration::try_from_secs_f64(wait.min(left).ceil() / SECOND).ok().map(|wait| wait.clamp(FEWEST, MOST))
}

struct Moving {
    track: Bounds<Pixels>,
    draft: Option<f64>,
    source: Live,
    now: f64,
    dragging: Option<u64>,
    escaped: bool,
    session: u64,
    before: f64,
    moved: bool,
    resting: Option<Task<()>>,
    settling: Option<Task<()>>,
}

impl Moving {
    fn new(source: Live, value: f64) -> Self {
        Self {
            track: Bounds::default(),
            draft: None,
            source,
            now: value,
            dragging: None,
            escaped: false,
            session: 0,
            before: value,
            moved: false,
            resting: None,
            settling: None,
        }
    }

    fn show(&mut self, source: &Live, now: f64, off: bool) {
        self.now = now;
        if off || source.read_only {
            self.session = self.session.wrapping_add(1);
            self.draft = None;
            self.dragging = None;
            self.escaped = false;
            self.moved = false;
            self.settling = None;
            self.resting = None;
        }
        let held = self.dragging.is_some() || self.resting.is_some();
        if self.source != *source {
            self.source = source.clone();
            if !held {
                self.draft = None;
                self.settling = None;
            }
        }
        if !held && self.draft.is_none() {
            self.before = now;
        }
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        let patience = Theme::of(cx).motion.settle;
        let session = self.session;
        self.settling = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(patience).await;
            let _ = this.update(cx, |this, cx| {
                if this.session == session {
                    this.draft = None;
                    this.settling = None;
                    cx.notify();
                }
            });
        }));
    }
}

#[derive(Clone)]
struct Hand {
    state: Entity<Moving>,
    range: Range,
    bound: bool,
    on_move: Option<Choose<f64>>,
    on_change: Option<Choose<f64>>,
}

impl Hand {
    fn now(&self, cx: &App) -> f64 {
        let state = self.state.read(cx);
        state.draft.unwrap_or(state.now)
    }

    fn is_dragging(&self, cx: &App) -> bool {
        self.state.read(cx).dragging.is_some()
    }

    fn start(&self, x: Pixels, window: &mut Window, cx: &mut App) {
        let had_resting = self.state.read(cx).resting.is_some();
        self.state.update(cx, |state, cx| {
            state.session = state.session.wrapping_add(1);
            state.dragging = Some(state.session);
            state.escaped = false;
            if !had_resting {
                state.moved = false;
            }
            state.resting = None;
            state.settling = None;
            cx.notify();
        });
        self.follow(x, window, cx);
    }

    fn cancel(&self, cx: &mut App) -> bool {
        self.state.update(cx, |state, cx| {
            if state.dragging.take().is_none() {
                return false;
            }
            state.session = state.session.wrapping_add(1);
            state.escaped = true;
            state.draft = None;
            state.moved = false;
            state.resting = None;
            state.settling = None;
            state.before = state.now;
            cx.notify();
            true
        })
    }

    fn go(&self, value: f64, window: &mut Window, cx: &mut App) {
        let value = self.range.snap(value);
        if self.now(cx) == value {
            return;
        }
        self.state.update(cx, |state, cx| {
            state.draft = Some(value);
            state.moved = true;
            state.settling = None;
            cx.notify();
        });
        if let Some(on_move) = &self.on_move {
            on_move(value, window, cx);
        }
    }

    fn done(&self, window: &mut Window, cx: &mut App) {
        let value = self.now(cx);
        let changed = self.state.update(cx, |state, cx| {
            state.session = state.session.wrapping_add(1);
            state.dragging = None;
            state.resting = None;
            let changed = state.draft.is_some() && (state.before != value || self.bound && state.moved);
            state.moved = false;
            state.before = value;
            if state.draft.is_some() {
                if !changed && state.draft == Some(state.now) {
                    state.draft = None;
                    state.settling = None;
                } else {
                    state.settle(cx);
                }
            }
            cx.notify();
            changed
        });
        if let (true, Some(on_change)) = (changed, &self.on_change) {
            on_change(value, window, cx);
        }
    }

    fn done_soon(&self, window: &mut Window, cx: &mut App) {
        if self.is_dragging(cx) {
            return;
        }
        let rest = Theme::of(cx).motion.rest;
        let hand = self.clone();
        let session = self.state.update(cx, |state, _| {
            state.session = state.session.wrapping_add(1);
            state.session
        });
        let task = window.spawn(cx, async move |cx| {
            cx.background_executor().timer(rest).await;
            let _ = cx.update(|window, cx| {
                if hand.state.read(cx).session == session {
                    hand.done(window, cx);
                }
            });
        });
        self.state.update(cx, |state, _| state.resting = Some(task));
    }

    fn nudge(&self, steps: f64, window: &mut Window, cx: &mut App) {
        self.push(steps * self.range.step(), window, cx);
    }

    fn push(&self, by: f64, window: &mut Window, cx: &mut App) {
        self.go(self.now(cx) + by, window, cx);
        self.done_soon(window, cx);
    }

    fn follow(&self, x: Pixels, window: &mut Window, cx: &mut App) {
        let track = self.state.read(cx).track;
        let width = f32::from(track.size.width);
        if width > 0.0 {
            self.go(self.range.at(f32::from(x - track.left()) / width), window, cx);
        }
    }
}

impl Slider {
    pub fn new(id: impl Into<gpui::ElementId>, name: impl Into<SharedString>, min: f64, max: f64, value: f64) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            range: Range { min, max, step: 1.0 },
            value,
            bound: None,
            unit: SharedString::default(),
            reading: false,
            wheel: true,
            wheel_step: None,
            clock: false,
            runs: None,
            disabled: false,
            on_move: None,
            on_change: None,
        }
    }

    pub fn step(mut self, step: f64) -> Self {
        self.range.step = step;
        self
    }

    pub fn bound(mut self, live: Entity<Live>) -> Self {
        self.bound = Some(live);
        self
    }

    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = unit.into();
        self
    }

    pub fn reading(mut self, reading: bool) -> Self {
        self.reading = reading;
        self
    }

    pub fn wheel(mut self, wheel: bool) -> Self {
        self.wheel = wheel;
        self
    }

    pub fn wheel_step(mut self, step: f64) -> Self {
        self.wheel_step = (step.is_finite() && step != 0.0).then_some(step);
        self
    }

    pub fn clock(mut self, clock: bool) -> Self {
        self.clock = clock;
        self
    }

    pub fn runs(mut self, from: u64, rate: f64) -> Self {
        self.runs = Some((from, rate));
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_move(mut self, change: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.on_move = Some(Rc::new(change));
        self
    }

    pub fn on_change(mut self, change: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let range = self.range;
        let bound = self.bound.as_ref().map(|live| live.read(cx).clone()).filter(|live| live.value.is_some() || live.unknown);
        let source = bound.unwrap_or_else(|| self.runs.map_or_else(|| Live::number(self.value), |(from, rate)| Live::walking(self.value, from, rate)));
        let now = now_ms(cx);
        let given = source.at(now).map_or(range.min, |given| given.clamp(range.min, range.max.max(range.min)));
        let pace = source.pace.filter(|_| given < range.max).map(|pace| pace.rate);
        wake_in((self.id.clone(), "running"), pace.and_then(|rate| next_look(&range, given, rate, self.clock)), window, cx);
        let off = self.disabled || self.bound.as_ref().is_some_and(|live| live.read(cx).read_only);
        let state = window.use_keyed_state((self.id.clone(), "moving"), cx, |_, _| Moving::new(source.clone(), given));
        state.update(cx, |state, _| state.show(&source, given, off));
        let hand = Hand { state: state.clone(), range, bound: self.bound.is_some(), on_move: self.on_move, on_change: self.on_change };
        let value = hand.now(cx);
        let share = range.share(value);
        let dragging = hand.is_dragging(cx);
        let words: SharedString = if self.bound.as_ref().is_some_and(|live| live.read(cx).unknown) { "—".to_owned() } else if self.clock { length((value / SECOND).max(0.0) as u64, theme.lang) } else { format!("{}{}", number_text(value), self.unit) }.into();
        let told = if source.pace.is_some() { range.snap(value) } else { value };
        let hold = window.use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| cx.focus_handle()).read(cx).clone();

        let thumb = div()
            .absolute()
            .top_0()
            .left(relative(share))
            .ml(unit(-THUMB / 2.0))
            .size(unit(THUMB))
            .rounded_full()
            .bg(colors.knob)
            .border(unit(if dragging { 4.0 } else { 3.0 }))
            .border_color(colors.accent);
        let watched = state.clone();
        let follower = hand.clone();
        let track = div()
            .relative()
            .flex_1()
            .min_w(unit(48.0))
            .h(unit(THUMB))
            .mx(unit(THUMB / 2.0))
            .child(watch_bounds(move |bounds, cx| watched.update(cx, |state, _| state.track = bounds)))
            .child(div().absolute().left(unit(-THUMB / 2.0)).right(unit(-THUMB / 2.0)).top(unit((THUMB - TRACK) / 2.0)).h(unit(TRACK)).rounded_full().bg(colors.track).outlined(colors.edge))
            .child(div().absolute().left(unit(-THUMB / 2.0)).right(relative(1.0 - share)).top(unit((THUMB - TRACK) / 2.0)).h(unit(TRACK)).rounded_full().bg(colors.accent))
            .child(thumb)
            .when(!off && lively(cx), |made| {
                made.child(
                    canvas(
                        |_, _, _| {},
                        move |_, (), window, _| {
                            let mover = follower.clone();
                            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                                if phase.capture() && mover.is_dragging(cx) {
                                    if event.pressed_button == Some(MouseButton::Left) { mover.follow(event.position.x, window, cx) } else { mover.done(window, cx) }
                                }
                            });
                            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                                if phase.capture() && event.button == MouseButton::Left && follower.is_dragging(cx) {
                                    follower.done(window, cx);
                                }
                            });
                        },
                    )
                    .absolute()
                    .size_0(),
                )
            });

        div()
            .id(self.id)
            .role(Role::Slider)
            .aria_label(self.name)
            .aria_numeric_value(told)
            .aria_min_numeric_value(range.min)
            .aria_max_numeric_value(range.max)
            .aria_numeric_value_step(range.step())
            .aria_value(words.clone())
            .aria_disabled(off)
            .w_full()
            .min_w_0()
            .h(theme.control_height(Size::M))
            .px(unit(3.0))
            .flex()
            .items_center()
            .gap(theme.space(Size::M))
            .rounded_full()
            .border(ring_width(&theme))
            .border_color(gpui::transparent_black())
            .child(track)
            .when(self.reading, |made| {
                made.child(div().flex_none().min_w(unit(36.0)).text_right().whitespace_nowrap().font_features(even_digits()).sized(&theme, Size::S).text_color(colors.dim).child(words))
            })
            .when(off, |made| made.opacity(FADED))
            .when(!off, |made| {
                let notch = self.wheel_step.unwrap_or_else(|| range.step());
                let (down, keys, more, less, wheel) = (hand.clone(), hand.clone(), hand.clone(), hand.clone(), hand);
                let focus = hold.clone();
                made.track_focus(&hold.clone().tab_stop(lively(cx)))
                    .cursor_pointer()
                    .focus_visible(move |style| style.border_color(colors.focus))
                    .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        window.focus(&hold, cx);
                        down.start(event.position.x, window, cx);
                    })
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        if !focus.is_focused(window) || window.default_prevented() {
                            return;
                        }
                        let stroke = &event.keystroke;
                        if stroke.key == "escape" && !stroke.modifiers.modified() {
                            if event.prefer_character_input
                                || editor_focus(window, cx) == EditorFocus::Composing
                                || cx.has_active_drag()
                                || DragOut::is_on(cx)
                            {
                                return;
                            }
                            if event.is_held {
                                if keys.state.read(cx).escaped {
                                    cx.stop_propagation();
                                }
                                return;
                            }
                            if keys.cancel(cx) {
                                cx.stop_propagation();
                            } else {
                                keys.state.update(cx, |state, _| state.escaped = false);
                            }
                            return;
                        }
                        keys.state.update(cx, |state, _| state.escaped = false);
                        let steps = match plain_key(event) {
                            Some("left" | "down") => -1.0,
                            Some("right" | "up") => 1.0,
                            Some("pagedown") => -10.0,
                            Some("pageup") => 10.0,
                            Some("home") => f64::NEG_INFINITY,
                            Some("end") => f64::INFINITY,
                            _ => return,
                        };
                        cx.stop_propagation();
                        if steps.is_finite() {
                            keys.nudge(steps, window, cx);
                        } else {
                            keys.go(if steps > 0.0 { range.max } else { range.min }, window, cx);
                            keys.done_soon(window, cx);
                        }
                    })
                    .on_a11y_action(AccessibleAction::Increment, move |_, window, cx| more.nudge(1.0, window, cx))
                    .on_a11y_action(AccessibleAction::Decrement, move |_, window, cx| less.nudge(-1.0, window, cx))
                    .when(self.wheel, |made| {
                        made.on_scroll(move |event, window, cx| {
                            let up = match event.delta {
                                ScrollDelta::Lines(delta) => delta.y,
                                ScrollDelta::Pixels(delta) => f32::from(delta.y) / 20.0,
                            };
                            if up != 0.0 {
                                cx.stop_propagation();
                                wheel.push(f64::from(up.signum()) * notch, window, cx);
                            }
                        })
                    })
            })
    }
}

#[cfg(test)]
mod tests;
