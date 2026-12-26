use std::rc::Rc;

use app_shell_core::{place::Rect, popup::{Anchor, Grip, resized}};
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
            resizing: None,
        }
    }

    pub fn rename(&mut self, name: SharedString, cx: &mut Context<Self>) {
        self.name = name;
        cx.notify();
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

    fn drag(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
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
        let sheet = if self.docked {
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
