use std::rc::Rc;

use gpui::{Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, Role, ScrollHandle, Stateful, StatefulInteractiveElement, Styled, ViewElement, Window, canvas, div, point, px};

use crate::{Size, Theme, Word, empty::{Empty, EmptyKind}, list::List, scope, stack::bar, unit};

#[derive(Default)]
struct Position {
    scroll: ScrollHandle,
    last: Option<(Pixels, Pixels, bool)>,
}

impl List {
    pub(in super::super) fn empty_view(&self, whole: Stateful<Div>, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let title = Word::Nothing.shared(theme.lang);
        let mut empty = match &self.spec.empty {
            Some(draw) => draw(window, cx),
            None => Empty::new("empty", EmptyKind::Nothing, title.clone()).into_any_element(),
        };
        let Some(limit) = self.spec.tallest else {
            return whole.child(empty);
        };
        let most = unit(limit.max(0.0));
        let whole = whole.min_h_0().max_h(most).overflow_hidden();
        let rem = window.rem_size();
        let height = most.to_pixels(rem);
        if height <= px(0.0) {
            return whole.h_0().child(scope(Rc::clone(theme), empty).still());
        }

        let padding = unit(24.0).to_pixels(rem);
        let icon = (theme.icon_size(Size::Xl) + theme.space(Size::Xs) + theme.space(Size::S)).to_pixels(rem);
        let line = theme.line_height(Size::M).to_pixels(rem);
        let short = height < padding * 2.0 + icon + line;
        if self.spec.empty.is_none() {
            if !short {
                return whole.child(empty);
            }
            let message = div().id("empty").role(Role::Status).aria_label(title.clone())
                .w_full().h(height).flex().items_center().justify_center().text_center().font_weight(FontWeight::MEDIUM).child(title);
            return whole.child(message);
        }

        let standard = empty.downcast_mut::<ViewElement<Empty>>().is_some();
        if standard && short {
            empty = div().w_full().flex().flex_col()
                .child(div().w_full().flex_none().my(-padding).child(empty))
                .into_any_element();
        }
        let inset = if standard && !short { padding } else { px(0.0) };
        let gap = theme.space(Size::S).to_pixels(rem);
        let position = window.use_keyed_state(("empty-scroll", cx.entity_id()), cx, |_, _| Position::default());
        let scroll = position.read(cx).scroll.clone();
        let action = self.handle.contains_focused(window, cx) && !self.handle.is_focused(window);
        let watch = canvas(move |_, window, cx| {
            position.update(cx, |position, _| {
                let scroll = &position.scroll;
                let room = scroll.bounds().size.height;
                let more = scroll.max_offset().y;
                if position.last.replace((room, more, action)) == Some((room, more, action)) || more <= px(0.0) {
                    return;
                }
                let offset = if action {
                    (more - inset).max(px(0.0))
                } else if standard {
                    (inset + icon - ((room - line) / 2.0).clamp(px(0.0), gap)).min(more)
                } else {
                    px(0.0)
                };
                if (scroll.offset().y + offset).abs() > px(0.5) {
                    scroll.set_offset(point(px(0.0), -offset));
                    window.request_animation_frame();
                }
            });
        }, |_, (), _, _| {});
        whole.track_focus(&self.handle.clone().tab_stop(false))
            .child(div().id("empty-body").w_full().max_h(most).overflow_y_scroll().track_scroll(&scroll).child(empty))
            .child(watch.absolute().size_0())
            .child(bar(theme, &scroll, cx))
    }
}
