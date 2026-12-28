use std::rc::Rc;

use gpui::{App, Bounds, CursorStyle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, RenderOnce, Styled, Window, black, canvas, div, point, px, white};

use crate::theme::unit;

const WIDE: f32 = 16.0;
const LONG: f32 = 32.0;
const THICK: f32 = 5.0;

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

#[derive(IntoElement)]
pub(super) struct Grips {
    pub(super) at: Bounds<Pixels>,
    pub(super) on_pull: OnPull,
}

impl RenderOnce for Grips {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { at, on_pull } = self;
        let held = window.use_keyed_state("grips", cx, |_, _| None::<Held>);
        let one = window.rem_size() / 16.0;
        let (wide, long, thick) = (one * WIDE, one * LONG, one * THICK);
        let made = [Edge::Left, Edge::Right, Edge::Bottom].map(|edge| {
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
            let (start, tell) = (held.clone(), on_pull.clone());
            div()
                .id(("grip", edge as usize))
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
                .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    start.update(cx, |held, cx| {
                        *held = Some(Held { edge, from: event.position });
                        cx.notify();
                    });
                    tell(Pull::Start, window, cx);
                })
                .child(div().w(bar.width).h(bar.height).rounded_full().bg(white()).border(px(0.5)).border_color(black().opacity(0.35)))
        });
        let watch = canvas(|_, _, _| {}, move |_, (), window, cx| {
            if held.read(cx).is_none() {
                return;
            }
            let (moving, tell) = (held.clone(), on_pull.clone());
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                let Some(now) = *moving.read(cx) else { return };
                if !phase.capture() {
                    return;
                }
                cx.stop_propagation();
                if event.pressed_button == Some(MouseButton::Left) {
                    tell(now.edge.pulled(now.from, event.position), window, cx);
                } else {
                    moving.update(cx, |held, _| *held = None);
                    tell(Pull::Done, window, cx);
                }
            });
            let (letting, tell) = (held.clone(), on_pull.clone());
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                if phase.capture() && letting.update(cx, |held, _| held.take()).is_some() {
                    tell(Pull::Done, window, cx);
                }
            });
            let (leaving, tell) = (held.clone(), on_pull.clone());
            window.on_key_event(move |event: &KeyDownEvent, phase, window, cx| {
                if phase.capture() && event.keystroke.key == "escape" && leaving.update(cx, |held, _| held.take()).is_some() {
                    cx.stop_propagation();
                    tell(Pull::Cancel, window, cx);
                }
            });
        }).absolute().size_0();
        div().absolute().inset_0().children(made).child(watch)
    }
}

pub(super) fn caption(text: gpui::SharedString) -> impl IntoElement {
    div().absolute().bottom(unit(12.0)).left_0().w_full().flex().justify_center()
        .child(div().px(unit(12.0)).py(unit(4.0)).rounded_full().bg(black().opacity(0.55)).text_color(white()).text_size(unit(12.0)).whitespace_nowrap().child(text))
}
