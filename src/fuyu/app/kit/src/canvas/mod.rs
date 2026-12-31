mod paint;

use std::{ops::Range, rc::Rc};

use gpui::{App, Bounds, ElementId, Entity, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, canvas, div, fill, point, prelude::FluentBuilder, px, size};

use crate::{reach::Reached, 
    Choose, Lang, Paint, Theme, Tone, control::{Ring, by_keyboard, plain_key},
    image::{Got, Seen, Wanted, picture}, live::{now_ms, wake_in},
    theme::{lively, unit},
};

pub type Spot = (f32, f32);
pub type Area = (f32, f32, f32, f32);
type OnKey = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App) -> bool>;

#[derive(Clone)]
pub enum Op {
    Line(Spot, Spot, f32, Tone),
    Rect(Area, Tone),
    Circle(Spot, f32, Tone),
    Path(Vec<Spot>, f32, Tone),
    Text(Spot, SharedString, f32, Tone),
    Image(Area, SharedString),
    Gradient(Area, Tone, Tone, bool),
    Clip(Area),
    Restore,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tint {
    pub ops: Range<usize>,
    pub from: Paint,
    pub to: Paint,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub ops: Range<usize>,
    pub key: SharedString,
    pub from: Spot,
    pub to: Spot,
    pub millis: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Click,
    Start,
    Drag,
    End,
    Cancel,
}

#[derive(IntoElement)]
pub struct Canvas {
    id: ElementId,
    name: SharedString,
    extent: Spot,
    ops: Vec<Op>,
    tints: Vec<Tint>,
    parts: Vec<Part>,
    motion: Option<(SharedString, Spot, Spot, u16)>,
    hint: Option<SharedString>,
    value: Option<SharedString>,
    on_key: Option<OnKey>,
    send: Option<Choose<(Phase, Spot)>>,
}

impl Canvas {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, width: u16, height: u16, ops: Vec<Op>) -> Self {
        let extent = (f32::from(width.clamp(1, 4096)), f32::from(height.clamp(1, 4096)));
        Self { id: id.into(), name: name.into(), extent, ops, tints: Vec::new(), parts: Vec::new(), motion: None, hint: None, value: None, on_key: None, send: None }
    }

    pub fn motion(mut self, key: impl Into<SharedString>, from: Spot, to: Spot, millis: u16) -> Self {
        self.motion = Some((key.into(), from, to, millis.max(1)));
        self
    }

    pub fn tints(mut self, tints: impl IntoIterator<Item = Tint>) -> Self {
        self.tints = tints.into_iter().collect();
        self
    }

    pub fn parts(mut self, parts: impl IntoIterator<Item = Part>) -> Self {
        self.parts = parts.into_iter().collect();
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn on_key(mut self, on_key: impl Fn(&KeyDownEvent, &mut Window, &mut App) -> bool + 'static) -> Self {
        self.on_key = Some(Rc::new(on_key));
        self
    }

    pub fn on_point(mut self, send: impl Fn((Phase, Spot), &mut Window, &mut App) + 'static) -> Self {
        self.send = Some(Rc::new(send));
        self
    }
}

#[derive(Default)]
struct Board {
    parts: Vec<(SharedString, u64)>,
    bounds: Bounds<Pixels>,
    cursor: Option<Spot>,
    down: Option<Spot>,
    dragging: bool,
    canceled: bool,
    began: Option<(SharedString, u64)>,
    _activation: Option<Subscription>,
}

fn local(bounds: Bounds<Pixels>, p: Point<Pixels>, extent: Spot) -> Spot {
    let x = f32::from(p.x - bounds.left()) / f32::from(bounds.size.width).max(1.0);
    let y = f32::from(p.y - bounds.top()) / f32::from(bounds.size.height).max(1.0);
    (x.clamp(0.0, 1.0) * extent.0, y.clamp(0.0, 1.0) * extent.1)
}

fn travel(from: Spot, to: Spot, t: f32) -> Spot {
    (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
}

#[derive(Clone)]
struct Hand {
    state: Entity<Board>,
    extent: Spot,
    send: Choose<(Phase, Spot)>,
}

impl Hand {
    fn cancel(&self, window: &mut Window, cx: &mut App) -> bool {
        let (had, dragging, at) = self.state.update(cx, |board, cx| {
            board._activation = None;
            let had = board.down.take().is_some();
            let dragging = std::mem::take(&mut board.dragging);
            if had || dragging {
                board.canceled = true;
                cx.notify();
            }
            (had || dragging, dragging, board.cursor.unwrap_or((self.extent.0 / 2.0, self.extent.1 / 2.0)))
        });
        if dragging {
            (self.send)((Phase::Cancel, at), window, cx);
        }
        had
    }

    fn follow(&self, pos: Point<Pixels>, up: bool, window: &mut Window, cx: &mut App) {
        let Some(start) = self.state.read(cx).down else { return };
        let here = local(self.state.read(cx).bounds, pos, self.extent);
        let (first, drag) = self.state.update(cx, |board, cx| {
            let first = !board.dragging && (here.0 - start.0).hypot(here.1 - start.1) >= 1.0;
            board.dragging |= first;
            board.cursor = Some(here);
            if up {
                board.down = None;
                board._activation = None;
            }
            cx.notify();
            (first, board.dragging)
        });
        if first {
            (self.send)((Phase::Start, start), window, cx);
        }
        if drag {
            (self.send)((if up { Phase::End } else { Phase::Drag }, here), window, cx);
        }
    }

    fn listen(self, window: &mut Window) {
        let mover = self.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase.capture() {
                mover.follow(event.position, event.pressed_button != Some(MouseButton::Left), window, cx);
            }
        });
        let upper = self.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase.capture() && event.button == MouseButton::Left {
                upper.follow(event.position, true, window, cx);
            }
        });
    }

    fn key(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let Some(key) = plain_key(event) else { return };
        let (w, h) = self.extent;
        let (x, y) = self.state.read(cx).cursor.unwrap_or((w / 2.0, h / 2.0));
        let next = match key {
            "left" => ((x - 1.0).max(0.0), y),
            "right" => ((x + 1.0).min(w), y),
            "up" => (x, (y - 1.0).max(0.0)),
            "down" => (x, (y + 1.0).min(h)),
            "home" => (0.0, 0.0),
            "end" => (w, h),
            _ => return,
        };
        cx.stop_propagation();
        self.state.update(cx, |board, cx| {
            board.cursor = Some(next);
            board.dragging = false;
            cx.notify();
        });
        if event.keystroke.modifiers.shift {
            for pair in [(Phase::Start, (x, y)), (Phase::Drag, next), (Phase::End, next)] {
                (self.send)(pair, window, cx);
            }
        }
    }
}

impl RenderOnce for Canvas {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let state = window.use_keyed_state((self.id.clone(), "board"), cx, |_, _| Board::default());
        let focus = window.use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| cx.focus_handle()).read(cx).clone();
        let seen = window.use_keyed_state((self.id.clone(), "pictures"), cx, |_, cx| Seen::new(cx));
        let scale = window.scale_factor() * f32::from(window.rem_size()) / 16.0;
        let wanted: Vec<_> = self.ops.iter().filter_map(|op| match op {
            Op::Image((_, _, w, h), key) => Some(Wanted::within(key.clone(), (w.max(*h) * scale).min(2048.0))),
            _ => None,
        }).collect();
        let token = Seen::holding(&seen, &wanted, cx);
        let images: Vec<_> = wanted.iter().map(|key| match picture(key, &token, seen.entity_id(), cx) {
            Got::Here(shown) => Some(shown),
            _ => None,
        }).collect();
        let now = now_ms(cx);
        let still = cx.reduce_motion() || !lively(cx);
        let share = |began: u64, ms: u16| if still { 1.0 } else { (now.saturating_sub(began) as f32 / f32::from(ms.max(1))).min(1.0) };
        let (offset, shifts, moving) = state.update(cx, |board, _| {
            let mut moving = false;
            let offset = match self.motion {
                None => {
                    board.began = None;
                    (0.0, 0.0)
                }
                Some((key, from, to, ms)) => {
                    let began = board.began.as_ref().filter(|(old, _)| old == &key).map_or(now, |(_, at)| *at);
                    board.began = Some((key, began));
                    let t = share(began, ms);
                    moving |= t < 1.0;
                    travel(from, to, t)
                }
            };
            let started: Vec<_> = self.parts.iter().map(|part| {
                (part.key.clone(), board.parts.iter().find(|(old, _)| *old == part.key).map_or(now, |(_, at)| *at))
            }).collect();
            let shifts: Vec<_> = self.parts.iter().zip(&started).map(|(part, (_, began))| {
                let t = share(*began, part.millis);
                moving |= t < 1.0;
                (part.ops.clone(), travel(part.from, part.to, t))
            }).collect();
            board.parts = started;
            (offset, shifts, moving)
        });
        wake_in((self.id.clone(), "slide"), moving.then_some(theme.motion.frame), window, cx);
        let (w, h) = self.extent;
        let cursor = state.read(cx).cursor.unwrap_or((w / 2.0, h / 2.0));
        let keys = by_keyboard(&focus, window);
        let hand = self.send.map(|send| Hand { state: state.clone(), extent: self.extent, send });
        let listen = hand.clone();
        let custom_key = self.on_key;
        let colors = theme.clone();
        let drawing = canvas(
            move |bounds, _, cx| state.update(cx, |board, _| board.bounds = bounds),
            move |bounds, (), window, cx| {
                let scale = f32::from(bounds.size.width) / w;
                let sheet = paint::Sheet { bounds, scale, theme: &colors, offset, tints: &self.tints, shifts: &shifts };
                sheet.draw(&self.ops, &images, window, cx);
                if let Some(hand) = listen {
                    hand.listen(window);
                    if keys {
                        let center = point(bounds.left() + px(cursor.0 * scale), bounds.top() + px(cursor.1 * scale));
                        for (r, color) in [(4.0, colors.colors.base), (2.5, colors.colors.focus)] {
                            let spot = Bounds::new(point(center.x - px(r), center.y - px(r)), size(px(2.0 * r), px(2.0 * r)));
                            window.paint_quad(fill(spot, color).corner_radii(px(r)));
                        }
                    }
                }
            },
        ).size_full();
        let hint = self.hint.unwrap_or_else(|| match theme.lang {
            Lang::Zh => "方向键移动，回车点击，按住 Shift 加方向键拖动",
            Lang::En => "Arrows move, Enter clicks, Shift and arrows drag",
        }.into());
        let value = self.value.unwrap_or_else(|| format!("{:.0}, {:.0}", cursor.0, cursor.1).into());
        div().id(self.id).role(if hand.is_some() { Role::Button } else { Role::Image }).aria_label(self.name)
            .w_full().min_w_0().max_w(unit(w)).flex_none().overflow_hidden()
            .when_some(hand, |made, hand| {
                let (down, keyboard) = (hand.clone(), hand.clone());
                made.track_focus(&focus.clone().tab_stop(lively(cx))).ring_when(keys, &theme).cursor_pointer()
                    .aria_description(hint).aria_value(value)
                    .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
                        window.focus(&focus, cx);
                        cx.stop_propagation();
                        let (extent, send) = (down.extent, down.send.clone());
                        down.state.update(cx, |board, cx| {
                            board.down = Some(local(board.bounds, event.position, down.extent));
                            board.cursor = board.down;
                            board.dragging = false;
                            board.canceled = false;
                            board._activation = Some(cx.observe_window_activation(window, move |board, window, cx| {
                                if !window.is_window_active() {
                                    board._activation = None;
                                    let had = board.down.take().is_some();
                                    let dragging = std::mem::take(&mut board.dragging);
                                    if had || dragging {
                                        board.canceled = true;
                                        let at = board.cursor.unwrap_or((extent.0 / 2.0, extent.1 / 2.0));
                                        if dragging {
                                            let send = send.clone();
                                            window.defer(cx, move |window, cx| send((Phase::Cancel, at), window, cx));
                                        }
                                        cx.notify();
                                    }
                                }
                            }));
                        });
                    })
                    .on_key_down(move |event, window, cx| {
                        if plain_key(event) == Some("escape") && !event.is_held && keyboard.cancel(window, cx) {
                            cx.stop_propagation();
                            return;
                        }
                        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            keyboard.state.update(cx, |board, _| board.canceled &= board.down.is_some());
                        }
                        if let Some(custom_key) = &custom_key && custom_key(event, window, cx) {
                            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                                keyboard.state.update(cx, |board, _| board.canceled = true);
                            }
                            cx.stop_propagation();
                            return;
                        }
                        keyboard.key(event, window, cx);
                    })
                    .on_activate(move |_, window, cx| {
                        cx.stop_propagation();
                        let (skip, at) = hand.state.update(cx, |board, _| {
                            let canceled = std::mem::take(&mut board.canceled);
                            (canceled || (board.dragging && !window.last_input_was_keyboard()), board.cursor.unwrap_or((w / 2.0, h / 2.0)))
                        });
                        if !skip {
                            (hand.send)((Phase::Click, at), window, cx);
                        }
                    })
            })
            .child(div().w_full().map(|mut body| { body.style().aspect_ratio = Some(w / h); body }).child(drawing))
    }
}

#[cfg(test)]
mod tests;
