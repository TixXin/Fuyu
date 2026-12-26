use std::rc::Rc;

use app_shell_core::{place::{Edge, Rect}, popup::{Anchor, Grip, edge_grip, resized}};
use app_shell_native::{Point, cursor};
use app_kit::{Radius, Size, Theme, button::Button, stage};
use gpui::{
    Context, CursorStyle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Role, SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, WindowControlArea,
    div, px,
};

use super::{Popup, PopupHost, Stays};
use crate::{letters::lettered, window::closes_a_window, words::Word};

pub const BAR: f32 = 32.0;

pub struct Sheet {
    popup: WeakEntity<Popup>,
    host: Rc<dyn PopupHost>,
    name: SharedString,
    barred: bool,
    stays: Stays,
    pinned: bool,
    pub(super) resizable: bool,
    pub(super) docked: bool,
    edge_handle: Option<Edge>,
    resizing: Option<(Point, Rect)>,
}

impl Sheet {
    pub fn new(
        popup: WeakEntity<Popup>,
        host: Rc<dyn PopupHost>,
        name: SharedString,
        barred: bool,
        stays: Stays,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let closing = popup.clone();
        window.on_window_should_close(cx, move |_, cx| {
            drop(closing.update(cx, |popup, cx| popup.close(cx)));
            false
        });
        cx.observe_window_bounds(window, |sheet, _, cx| {
            let popup = sheet.popup.clone();
            cx.defer(move |cx| drop(popup.update(cx, |popup, cx| popup.moved(cx))));
        })
        .detach();
        Self {
            popup,
            host,
            name,
            barred,
            stays,
            pinned: false,
            resizable: false,
            docked: false,
            edge_handle: None,
            resizing: None,
        }
    }

    pub fn rename(&mut self, name: SharedString, cx: &mut Context<Self>) {
        self.name = name;
        cx.notify();
    }

    pub(super) fn enable_edge_drag(&mut self, side: Edge, window: &mut Window, cx: &mut Context<Self>) {
        self.edge_handle = Some(side);
        cx.observe_window_activation(window, |sheet, window, cx| {
            if !window.is_window_active() {
                sheet.cancel_edge(window, cx);
            }
        }).detach();
    }

    fn cancel_edge(&self, window: &Window, cx: &mut Context<Self>) -> bool {
        self.popup.update(cx, |popup, cx| {
            popup.owns_edge_drag(window) && popup.cancel_edge_drag(cx)
        }).unwrap_or(false)
    }

    fn grip(&self, cx: &mut Context<Self>) -> gpui::Div {
        div()
            .absolute()
            .bottom_0()
            .right_0()
            .size(px(14.0))
            .cursor(CursorStyle::ResizeUpLeftDownRight)
            .block_mouse_except_scroll()
            .on_mouse_down(MouseButton::Left, cx.listener(|sheet, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                let start = sheet.popup.read_with(cx, |popup, _| popup.frame_on_screen());
                sheet.resizing = cursor().zip(start.ok().flatten());
            }))
    }

    fn drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.edge_handle.is_some() {
            if event.pressed_button == Some(MouseButton::Left) {
                self.edge_motion(window, false, cx);
            }
            return;
        }
        let Some((from, start)) = self.resizing else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            self.resizing = None;
            return;
        }
        let Some(at) = cursor() else { return };
        let Some(spot) = super::look::spot(Anchor::At((start.left, start.top)), None) else { return };
        let grip = Grip { east: true, south: true, ..Grip::default() };
        let delta = (at.x - from.x, at.y - from.y);
        let frame = resized(start, grip, delta, spot.scale, spot.work);
        drop(self.popup.update(cx, |popup, cx| {
            popup.move_resize(app_shell_core::popup::logical(frame, spot.scale as f32), cx);
        }));
    }

    fn edge_motion(&self, window: &Window, released: bool, cx: &mut Context<Self>) {
        if self.popup.update(cx, |popup, cx| {
            popup.owns_edge_drag(window) && popup.follow_edge(released, cx)
        }).unwrap_or(false) {
            cx.stop_propagation();
        }
    }

    pub fn pin(&mut self, pinned: bool, cx: &mut Context<Self>) {
        self.pinned = pinned;
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let closes_a_window = closes_a_window(stroke);
        let escapes = stroke.key == "escape" && !stroke.modifiers.modified();
        if !closes_a_window && !escapes {
            return;
        }
        cx.stop_propagation();
        let taken = event.is_held || escapes && self.host.escape(cx);
        if !taken {
            drop(self.popup.update(cx, |popup, cx| popup.close(cx)));
        }
    }

    fn bar(&self, theme: &Theme) -> impl IntoElement {
        let (pin, close) = (self.popup.clone(), self.popup.clone());
        let pinned = self.pinned;
        let (icon, says) = if pinned {
            ("pin-off", Word::Unpin)
        } else {
            ("pin", Word::Pin)
        };
        lettered(theme)
            .flex_none()
            .h(px(BAR))
            .pl(theme.space(Size::M))
            .pr(theme.space(Size::Xs))
            .flex()
            .items_center()
            .gap(theme.space(Size::Xs))
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .window_control_area(WindowControlArea::Drag)
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                    .text_color(theme.colors.dim)
                    .child(div().min_w(px(0.0)).truncate().child(self.name.clone())),
            )
            .children((self.stays == Stays::WhileUsed).then(|| {
                Button::icon_only("pin", icon, says.text(theme.lang))
                    .size(Size::S)
                    .on_press(move |_, cx| {
                        drop(pin.update(cx, |popup, cx| popup.pin(!pinned, cx)));
                    })
            }))
            .child(
                Button::icon_only("close", "x", Word::Close.text(theme.lang))
                    .size(Size::S)
                    .on_press(move |_, cx| {
                        drop(close.update(cx, |popup, cx| popup.close(cx)));
                    }),
            )
    }
}

impl Render for Sheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let host = Rc::clone(&self.host);
        let content = host.content(window, cx);
        let sheet = div()
            .id("popup")
            .role(Role::Dialog)
            .aria_label(self.name.clone())
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(theme.colors.base);
        let sheet = if let Some(side) = self.edge_handle {
            let room = window.viewport_size();
            let area = edge_grip(side, f32::from(room.width).into(), f32::from(room.height).into());
            let cursor = if side.is_side() { CursorStyle::ResizeLeftRight } else { CursorStyle::ResizeUpDown };
            let grip = div().absolute()
                .left(px(area.left as f32)).top(px(area.top as f32))
                .w(px(area.width as f32)).h(px(area.height as f32))
                .cursor(cursor);
            sheet
                .capture_any_mouse_down(cx.listener(move |sheet, event: &MouseDownEvent, window, cx| {
                    let x = f64::from(f32::from(event.position.x));
                    let y = f64::from(f32::from(event.position.y));
                    if event.button == MouseButton::Left
                        && (area.left..area.right()).contains(&x)
                        && (area.top..area.bottom()).contains(&y)
                        && sheet.popup.update(cx, |popup, cx| popup.press_edge(window, cx)).unwrap_or(false)
                    {
                        cx.stop_propagation();
                    }
                }))
                .capture_any_mouse_up(cx.listener(|sheet, event: &MouseUpEvent, window, cx| {
                    if event.button == MouseButton::Left {
                        sheet.edge_motion(window, true, cx);
                    }
                }))
                .on_mouse_up_out(MouseButton::Left, cx.listener(|sheet, _, window, cx| {
                    sheet.edge_motion(window, true, cx);
                }))
                .capture_key_down(cx.listener(|sheet, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified()
                        && sheet.cancel_edge(window, cx)
                    {
                        cx.stop_propagation();
                    }
                }))
                .child(content)
                .child(grip)
        } else if self.docked {
            sheet.child(content)
        } else {
            sheet
                .rounded(theme.radius(Radius::Large))
                .border_1()
                .border_color(theme.colors.line_strong)
                .capture_any_mouse_down(cx.listener(|sheet, _, _, cx| {
                    drop(sheet.popup.update(cx, |popup, cx| popup.touched(cx)));
                }))
                .children(self.barred.then(|| self.bar(&theme)))
                .child(div().flex_1().min_h(px(0.0)).child(content))
                .children(self.resizable.then(|| self.grip(cx)))
        };
        div()
            .size_full()
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(MouseButton::Left, cx.listener(|sheet, _: &MouseUpEvent, _, _| {
                sheet.resizing = None;
            }))
            .child(stage(theme, sheet))
    }
}
