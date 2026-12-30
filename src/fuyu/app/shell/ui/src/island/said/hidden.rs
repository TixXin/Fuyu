use app_kit::scope;
use app_shell_core::motion::shape::{Frame, Shape};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Styled,
    Window, div, px,
};

use super::Island;
use crate::{
    banner::{Card, CardScroll, WIDTH},
    outline::ground,
};

impl Island {
    pub(in crate::island) fn redraw_hidden(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(floor) = self.said.as_ref().and_then(|said| said.floor.as_ref()) {
            window.focus(floor, cx);
        } else {
            window.blur(cx);
        }
        window.refresh();
        let owner = cx.weak_entity();
        let serial = self.away.toast_serial;
        let showing = self.said.is_some();
        window.defer(cx, move |window, cx| {
            let Some(island) = owner.upgrade() else { return };
            let current = |state: &Self| {
                state.is_hidden() && state.away.toast_serial == serial && state.said.is_some() == showing
            };
            if !current(island.read(cx)) {
                return;
            }
            window.draw(cx).clear(cx);
            if showing {
                island.update(cx, |island, cx| {
                    if current(island) {
                        island.appear(true, window, cx);
                    }
                });
            }
        });
    }

    pub(in crate::island) fn draw_hidden(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.face = self.wanted_face();
        let floor = self.said.as_ref().and_then(|said| said.floor.clone());
        let Some((notice, floor)) = self.said_as_a_card().zip(floor) else {
            if let Some(last) = self.drawn.take() {
                self.glaze(last, 0.0, 1.0, window, cx);
            }
            self.put_down(window, cx);
            return div().into_any_element();
        };
        let theme = Self::theme(cx);
        let width = WIDTH.max(self.bare_width);
        let card = Card {
            notice: &notice,
            width: width as f32,
            inside_panel: false,
            notch: self.lines.notch(),
            more: 0,
            scroll: &CardScroll::default(),
            has_more: false,
            is_read: false,
            asking: None,
            can_open: false,
            answered: None,
        };
        let placed = card.place(self.room.height as f32, 0.0, self.host.as_ref(), &theme, window, cx);
        let frame = Frame::expanded(Shape {
            width,
            height: f64::from(placed.height),
            radii: self.settings.bar_radii().map(|radius| radius * self.settings.collapsed_scale),
        });
        let shape = self.place_outline(frame, None, window);
        self.glaze(shape, 1.0, 1.0, window, cx);
        self.put_down(window, cx);
        div()
            .size_full()
            .child(ground(shape, vec![(0.0, theme.colors.base)]))
            .child(
                div()
                    .id("hidden-word")
                    .track_focus(&floor)
                    .on_key_down(|event: &KeyDownEvent, window, cx| {
                        let key = &event.keystroke;
                        let mods = key.modifiers;
                        if key.key == "tab" && !mods.control && !mods.alt && !mods.platform {
                            cx.stop_propagation();
                            if mods.shift {
                                window.focus_prev(cx);
                            } else {
                                window.focus_next(cx);
                            }
                        }
                    })
                    .absolute()
                    .left(px(shape.left))
                    .top(px(shape.top))
                    .w(px(shape.width))
                    .h(px(shape.height))
                    .overflow_hidden()
                    .child(scope(theme, placed.element)),
            )
            .into_any_element()
    }
}
