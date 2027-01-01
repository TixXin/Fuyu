use std::rc::Rc;

use gpui::{App, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, anchored, div, prelude::FluentBuilder};
use gpui_base::input::Escape;

use crate::{button::Button, control::{Press, plain_key}, popup::{give_back, raise, sheet}, shortcut::{EditorFocus, editor_focus, has_active_confirmation, on_floor, try_cancel_confirmation}, stage::{NextField, PreviousField}, theme::{Radius, Size, Theme, area, lively, popup_layer, scope, unit}, tween::Tween};

const WIDE: f32 = 340.0;
const GAP: f32 = 8.0;
const EDGE: f32 = 40.0;
const SCRIM: f32 = 0.35;
const LATE: f32 = 0.25;
const TRAIL: f32 = 28.0;

#[derive(IntoElement)]
pub struct Drawer {
    id: gpui::ElementId,
    title: SharedString,
    close: SharedString,
    open: bool,
    width: f32,
    children: Vec<gpui::AnyElement>,
    head: Option<gpui::AnyElement>,
    foot: Option<gpui::AnyElement>,
    on_close: Option<Press>,
}

struct Held {
    slid: Tween,
    inside: FocusHandle,
    end: FocusHandle,
    before: Option<FocusHandle>,
    open: bool,
}

impl Drawer {
    pub fn new(id: impl Into<gpui::ElementId>, title: impl Into<SharedString>, close: impl Into<SharedString>, open: bool) -> Self {
        Self { id: id.into(), title: title.into(), close: close.into(), open, width: WIDE, children: Vec::new(), head: None, foot: None, on_close: None }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn head(mut self, head: impl IntoElement) -> Self {
        self.head = Some(head.into_any_element());
        self
    }

    pub fn foot(mut self, foot: impl IntoElement) -> Self {
        self.foot = Some(foot.into_any_element());
        self
    }

    pub fn on_close(mut self, close: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(close));
        self
    }
}

impl ParentElement for Drawer {
    fn extend(&mut self, elements: impl IntoIterator<Item = gpui::AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Drawer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let state = window.use_keyed_state((self.id.clone(), "drawer"), cx, |_, cx| Held { slid: Tween::new(0.0), inside: cx.focus_handle(), end: cx.focus_handle(), before: None, open: false });
        let open = self.open;
        state.update(cx, |held, cx| {
            if held.open == open {
                return;
            }
            held.open = open;
            held.slid.aim(if open { 1.0 } else { 0.0 }, cx);
            if open {
                held.before = window.focused(cx);
                window.focus(&held.inside, cx);
            } else {
                let is_inside = held.inside.contains_focused(window, cx) || on_floor(window, cx);
                if let Some(before) = held.before.take().filter(|_| is_inside) {
                    give_back(before, window, cx);
                }
            }
        });
        let (slid, inside, end) = {
            let held = state.read(cx);
            (held.slid.now(window, cx), held.inside.clone(), held.end.clone())
        };
        let whole = div().id(self.id);
        if !open && slid <= 0.0 {
            return whole;
        }
        let close: Press = {
            let on_close = self.on_close;
            Rc::new(move |window, cx| {
                if let Some(on_close) = &on_close {
                    on_close(window, cx);
                }
            })
        };
        let top = open.then(|| {
            let close = Rc::clone(&close);
            popup_layer(cx, move |window, cx| close(window, cx))
        });
        let area = area(window, cx);
        let width = unit(self.width).to_pixels(window.rem_size()).min(area.size.width - unit(EDGE).to_pixels(window.rem_size()));
        let gap = unit(GAP).to_pixels(window.rem_size());
        let late = ((slid - LATE) / (1.0 - LATE)).clamp(0.0, 1.0);
        let pressed = Rc::clone(&close);
        let scrim = div()
            .id("scrim")
            .absolute()
            .inset_0()
            .bg(theme.colors.shadow.opacity(SCRIM * slid))
            .when_some(top, |made, top| {
                made.occlude().on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    if top() {
                        pressed(window, cx);
                    }
                })
            });
        let by_button = Rc::clone(&close);
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(theme.space(Size::M))
            .p(theme.space(Size::L))
            .child(div().flex_1().min_w_0().child(match self.head {
                Some(head) => head,
                None => div().font_weight(gpui::FontWeight::BOLD).child(self.title.clone()).into_any_element(),
            }))
            .child(Button::icon_only("close", "x", self.close).on_press(move |window, cx| by_button(window, cx)));
        let body = div()
            .id("body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(theme.space(Size::L))
            .pb(theme.space(Size::L))
            .child(div().relative().left(unit(TRAIL * (1.0 - late))).opacity(late).flex().flex_col().gap(theme.space(Size::L)).children(self.children));
        let (escape, key) = (Rc::clone(&close), close);
        let (next_inside, prev_inside, prev_end) = (inside.clone(), inside.clone(), end.clone());
        let body_panel = div()
            .id("panel")
            .role(Role::Dialog)
            .aria_label(self.title)
            .track_focus(&inside)
            .size_full()
            .flex()
            .flex_col()
            .on_action(move |_: &NextField, window, cx| {
                if editor_focus(window, cx) == EditorFocus::Composing {
                    return;
                }
                cx.stop_propagation();
                window.focus_next(cx);
                if !next_inside.contains_focused(window, cx) {
                    window.focus(&next_inside, cx);
                    window.focus_next(cx);
                    if !next_inside.contains_focused(window, cx) {
                        window.focus(&next_inside, cx);
                    }
                }
            })
            .on_action(move |_: &PreviousField, window, cx| {
                if editor_focus(window, cx) == EditorFocus::Composing {
                    return;
                }
                cx.stop_propagation();
                window.focus_prev(cx);
                if !prev_inside.contains_focused(window, cx) || prev_inside.is_focused(window) {
                    window.focus(&prev_end, cx);
                    window.focus_prev(cx);
                    if !prev_inside.contains_focused(window, cx) {
                        window.focus(&prev_inside, cx);
                    }
                }
            })
            .on_action(move |_: &Escape, window, cx| {
                if editor_focus(window, cx) == EditorFocus::Composing || has_active_confirmation(window, cx) {
                    if editor_focus(window, cx) != EditorFocus::Composing {
                        cx.propagate();
                    }
                    return;
                }
                cx.stop_propagation();
                escape(window, cx);
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if plain_key(event) == Some("escape") && !event.is_held {
                    if editor_focus(window, cx) == EditorFocus::Composing || try_cancel_confirmation(event, window, cx) {
                        return;
                    }
                    cx.stop_propagation();
                    key(window, cx);
                }
            })
            .child(head)
            .child(body)
            .children(self.foot.map(|foot| div().flex_none().w_full().p(theme.space(Size::M)).border_t_1().border_color(theme.colors.line).child(foot)))
            .child(div().size_0().track_focus(&end));
        let body_panel = if open && lively(cx) && !crate::shortcut::is_measuring(window, cx) {
            scope(Rc::clone(&theme), body_panel).shortcut_layer(state.entity_id()).into_any_element()
        } else {
            body_panel.into_any_element()
        };
        let panel = sheet(&theme)
            .absolute()
            .top(gap)
            .bottom(gap)
            .right(gap - (width + gap * 2.0) * (1.0 - slid))
            .w(width)
            .rounded(theme.radius(Radius::Large))
            .child(body_panel);
        let cover = div().w(area.size.width).h(area.size.height).relative().overflow_hidden().child(scrim).child(panel);
        whole.child(raise(&theme, anchored().position(area.origin), cover, cx))
    }
}
