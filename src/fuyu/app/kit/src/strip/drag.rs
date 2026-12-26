use std::time::Duration;

use gpui::{App, Bounds, Context, Div, Entity, FocusHandle, InteractiveElement, KeyDownEvent, MouseButton, MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Stateful, Subscription, Task, Window, px};
use gpui_base::input::Escape;

use crate::control::{Choose, Press};

const SLOP: f32 = 5.0;
const MIDDLE: f32 = 12.0;

struct Pressing {
    origin: Point<Pixels>,
    from_right: bool,
    wait: Option<Task<()>>,
    target: Option<bool>,
    _blur: Subscription,
    _activation: Subscription,
}

#[derive(Default)]
pub(crate) struct SideDrag {
    frame: Bounds<Pixels>,
    visible: Bounds<Pixels>,
    scale: f32,
    press: Option<Pressing>,
}

impl SideDrag {
    pub(crate) fn held(&self) -> bool {
        self.press.as_ref().is_some_and(|press| press.wait.is_none())
    }

    pub(crate) fn target(&self) -> Option<bool> {
        self.press.as_ref()?.target
    }

    pub(super) fn pressed(&self) -> bool {
        self.press.is_some()
    }

    fn start(&mut self, origin: Point<Pixels>, from_right: bool, delay: Duration, handle: &FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(handle, cx);
        let wait = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(press) = &mut this.press {
                    press.wait = None;
                    cx.notify();
                }
            });
        });
        self.press = Some(Pressing {
            origin,
            from_right,
            wait: Some(wait),
            target: None,
            _blur: cx.on_blur(handle, window, |this, _, cx| this.cancel(cx)),
            _activation: cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.cancel(cx);
                }
            }),
        });
        cx.notify();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.press.take().is_some() {
            cx.notify();
        }
    }

    fn follow(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(press) = &mut self.press else { return };
        if !self.visible.contains(&at) {
            self.cancel(cx);
            return;
        }
        if (at - press.origin).magnitude() <= f64::from(SLOP * self.scale) {
            if press.target.take().is_some() {
                cx.notify();
            }
            return;
        }
        if press.wait.is_some() {
            self.cancel(cx);
            return;
        }
        let distance = at.x - self.frame.center().x;
        let margin = px(MIDDLE * self.scale).min(self.frame.size.width * 0.1);
        let right = if distance.abs() <= margin { press.target.unwrap_or(press.from_right) } else { distance > px(0.0) };
        if press.target != Some(right) {
            press.target = Some(right);
            cx.notify();
        }
    }

    pub(crate) fn watch(drag: &Entity<Self>, frame: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        drag.update(cx, |this, _| {
            this.frame = frame;
            this.visible = frame.intersect(&window.content_mask().bounds);
            this.scale = f32::from(window.rem_size()) / 16.0;
        });
        let (moved, left) = (drag.clone(), drag.clone());
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
            if phase.capture() && moved.read(cx).pressed() {
                moved.update(cx, |this, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        this.follow(event.position, cx);
                    } else {
                        this.cancel(cx);
                    }
                });
            }
        });
        window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
            if phase.capture() {
                left.update(cx, Self::cancel);
            }
        });
    }

    pub(super) fn bind(
        drag: Entity<Self>,
        button: Stateful<Div>,
        handle: FocusHandle,
        from_right: bool,
        delay: Duration,
        press: Option<Press>,
        arrow: Option<Choose<bool>>,
    ) -> Stateful<Div> {
        let (start, key, escape) = (drag.clone(), drag.clone(), drag.clone());
        let lift = move |inside, event: &MouseUpEvent, window: &mut Window, cx: &mut App| {
            if event.button != MouseButton::Left || !drag.read(cx).pressed() {
                return;
            }
            let released = drag.update(cx, |this, cx| {
                this.follow(event.position, cx);
                let released = this.press.take()?;
                cx.notify();
                Some(released)
            });
            let Some(released) = released else { return };
            cx.stop_propagation();
            if let Some(right) = released.target {
                if right != released.from_right && let Some(arrow) = &arrow {
                    arrow(right, window, cx);
                }
            } else if inside && released.wait.is_some() && let Some(press) = &press {
                press(window, cx);
            }
        };
        let outside = lift.clone();
        button
            .capture_any_mouse_down(move |event, window, cx| {
                if event.button == MouseButton::Left {
                    cx.stop_propagation();
                    start.update(cx, |this, cx| this.start(event.position, from_right, delay, &handle, window, cx));
                } else if event.button == MouseButton::Right {
                    start.update(cx, Self::cancel);
                    window.focus(&handle, cx);
                }
            })
            .capture_any_mouse_up(move |event, window, cx| lift(true, event, window, cx))
            .on_mouse_up_out(MouseButton::Left, move |event, window, cx| outside(false, event, window, cx))
            .capture_action(move |_: &Escape, _, cx| {
                if escape.read(cx).pressed() {
                    escape.update(cx, Self::cancel);
                    cx.stop_propagation();
                }
            })
            .capture_key_down(move |event: &KeyDownEvent, _, cx| {
                if key.read(cx).pressed() {
                    key.update(cx, Self::cancel);
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                    }
                }
            })
    }
}
