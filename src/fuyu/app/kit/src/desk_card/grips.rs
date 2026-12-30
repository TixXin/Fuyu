use std::rc::Rc;

use gpui::{App, Bounds, CursorStyle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, RenderOnce, Styled, Subscription, Window, black, canvas, div, point, px, white};

use crate::shortcut::{EditorFocus, editor_focus};

const WIDE: f32 = 16.0;
const LONG: f32 = 32.0;
const THICK: f32 = 5.0;

use gpui::{Role, StatefulInteractiveElement};
use crate::{control::Ring, theme::{Theme, lively}};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pull {
    Start,
    By { wide: f32, tall: f32 },
    Done,
    Cancel,
}

pub(super) type OnPull = Rc<dyn Fn(Pull, &mut Window, &mut App)>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Edge {
    Left,
    Right,
    Bottom,
}

impl Edge {
    pub(super) fn pulled(self, from: Point<Pixels>, to: Point<Pixels>) -> Pull {
        let (x, y) = (f32::from(to.x - from.x), f32::from(to.y - from.y));
        match self {
            Self::Left => Pull::By { wide: -x * 2.0, tall: 0.0 },
            Self::Right => Pull::By { wide: x * 2.0, tall: 0.0 },
            Self::Bottom => Pull::By { wide: 0.0, tall: y },
        }
    }
}

#[derive(Clone, Copy)]
struct Held {
    edge: Edge,
    from: Point<Pixels>,
}

#[derive(Default)]
struct State {
    held: Option<Held>,
    _activation: Option<Subscription>,
}

impl State {
    fn clear(&mut self) -> Option<Held> {
        self._activation = None;
        self.held.take()
    }
}

#[derive(IntoElement)]
pub(super) struct Grips {
    pub(super) at: Bounds<Pixels>,
    pub(super) bottom: bool,
    pub(super) on_pull: OnPull,
}

impl RenderOnce for Grips {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { at, bottom, on_pull } = self;
        let held = window.use_keyed_state("grips", cx, |_, _| State::default());
        let one = window.rem_size() / 16.0;
        let (wide, long, thick) = (one * WIDE, one * LONG, one * THICK);
        let edges: &[Edge] = if bottom { &[Edge::Left, Edge::Right, Edge::Bottom] } else { &[Edge::Left, Edge::Right] };
        let made = edges.iter().copied().map(|edge| {
            let tall = long.min(at.size.height * 0.7);
            let (spot, bar, cursor) = match edge {
                Edge::Left | Edge::Right => {
                    let x = if edge == Edge::Left { at.left() } else { at.right() };
                    let area = Bounds::new(point(x - wide * 0.5, at.top()), gpui::size(wide, (at.size.height - wide * 0.5).max(thick)));
                    (area, gpui::size(thick, tall), CursorStyle::ResizeLeftRight)
                }
                Edge::Bottom => {
                    let area = Bounds::new(point(at.left() + wide, at.bottom() - wide * 0.5), gpui::size((at.size.width - wide * 2.0).max(thick), wide));
                    (area, gpui::size(one * 44.0, thick), CursorStyle::ResizeUpDown)
                }
            };
            let (start, tell, keyed) = (held.clone(), on_pull.clone(), on_pull.clone());
            let (theme, live) = (Theme::of(cx), lively(cx));
            div()
                .id(("grip", edge as usize))
                .role(Role::Slider)
                .focusable()
                .tab_stop(live)
                .rounded_full()
                .ring(&theme)
                .absolute()
                .left(spot.left())
                .top(spot.top())
                .w(spot.size.width)
                .h(spot.size.height)
                .flex()
                .items_center()
                .justify_center()
                .occlude()
                .cursor(cursor)
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let held = event.keystroke.modifiers;
                    if held.control || held.alt || held.platform || held.function {
                        return;
                    }
                    let step = if held.shift { 10.0 } else { 2.0 };
                    let delta = match (edge, event.keystroke.key.as_str()) {
                        (Edge::Left, "left") => Some(Pull::By { wide: step * 2.0, tall: 0.0 }),
                        (Edge::Left, "right") => Some(Pull::By { wide: -step * 2.0, tall: 0.0 }),
                        (Edge::Right, "right") => Some(Pull::By { wide: step * 2.0, tall: 0.0 }),
                        (Edge::Right, "left") => Some(Pull::By { wide: -step * 2.0, tall: 0.0 }),
                        (Edge::Bottom, "down") => Some(Pull::By { wide: 0.0, tall: step }),
                        (Edge::Bottom, "up") => Some(Pull::By { wide: 0.0, tall: -step }),
                        _ => None,
                    };
                    if let Some(delta) = delta {
                        cx.stop_propagation();
                        keyed(Pull::Start, window, cx);
                        keyed(delta, window, cx);
                        keyed(Pull::Done, window, cx);
                    }
                })
                .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let cancel_tell = tell.clone();
                    start.update(cx, |state, cx| {
                        state.held = Some(Held { edge, from: event.position });
                        state._activation = Some(cx.observe_window_activation(window, move |state, window, cx| {
                            if !window.is_window_active() && state.clear().is_some() {
                                let tell = cancel_tell.clone();
                                window.defer(cx, move |window, cx| tell(Pull::Cancel, window, cx));
                                cx.notify();
                            }
                        }));
                        cx.notify();
                    });
                    tell(Pull::Start, window, cx);
                })
                .child(div().w(bar.width).h(bar.height).rounded_full().bg(white()).border(px(0.5)).border_color(black().opacity(0.35)))
        }).collect::<Vec<_>>();
        let watch = canvas(|_, _, _| {}, move |_, (), window, cx| {
            if held.read(cx).held.is_none() {
                return;
            }
            let (moving, tell) = (held.clone(), on_pull.clone());
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                let Some(now) = moving.read(cx).held else { return };
                if !phase.capture() {
                    return;
                }
                if !window.is_window_active() {
                    if moving.update(cx, |state, _| state.clear()).is_some() {
                        tell(Pull::Cancel, window, cx);
                    }
                    return;
                }
                cx.stop_propagation();
                if event.pressed_button == Some(MouseButton::Left) {
                    tell(now.edge.pulled(now.from, event.position), window, cx);
                } else {
                    moving.update(cx, |state, _| state.clear());
                    tell(Pull::Done, window, cx);
                }
            });
            let (letting, tell) = (held.clone(), on_pull.clone());
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                if phase.capture() && letting.update(cx, |state, _| state.clear()).is_some() {
                    tell(Pull::Done, window, cx);
                }
            });
            let (leaving, tell) = (held.clone(), on_pull.clone());
            window.on_key_event(move |event: &KeyDownEvent, phase, window, cx| {
                if phase.capture()
                    && event.keystroke.key == "escape"
                    && !event.keystroke.modifiers.modified()
                    && !event.is_held
                    && editor_focus(window, cx) != EditorFocus::Composing
                    && leaving.update(cx, |state, _| state.clear()).is_some()
                {
                    cx.stop_propagation();
                    tell(Pull::Cancel, window, cx);
                }
            });
        }).absolute().size_0();
        div().absolute().inset_0().children(made).child(watch)
    }
}
