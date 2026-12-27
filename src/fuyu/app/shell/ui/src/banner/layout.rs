use app_kit::{Size, Theme, badge::measuring, button::Button, unit};
use gpui::{
    AnyElement, App, AvailableSpace, Context, Div, FontWeight, IntoElement, ParentElement,
    SharedString, Styled, Window, div, px, relative, size,
};

use super::{Card, answer_button, labels};
use crate::{host::Host, island::Island, letters::lettered, words::Word};

#[derive(Clone, Copy, Default)]
pub(super) struct Layout {
    pub reader: f32,
    pub icon_hint: bool,
    pub icon_with_caption: bool,
    pub compact: bool,
    pub scroll_buttons: bool,
}

pub(crate) struct Placed {
    pub element: AnyElement,
    pub height: f32,
}

impl Layout {
    pub fn caption(label: &str, message: SharedString, theme: &Theme) -> Div {
        div()
            .ml_auto()
            .max_w(relative(0.6))
            .flex()
            .flex_none()
            .items_center()
            .gap(theme.space(Size::Xs))
            .text_size(theme.text_size(Size::Xs))
            .text_color(theme.colors.dim)
            .children((!label.is_empty()).then(|| div().min_w_0().truncate().child(label.to_owned())))
            .children((!label.is_empty()).then(|| div().flex_none().child("·")))
            .child(div().flex_none().max_w_full().truncate().child(message))
    }
}

impl Card<'_> {
    fn heading(&self, theme: &Theme, window: &mut Window, cx: &mut Context<Island>) -> Layout {
        let rem = window.rem_size();
        let px_of = |length: gpui::Rems| f32::from(length.to_pixels(rem));
        let side = if self.inside_panel { theme.space(Size::L) } else { unit(18.0) };
        let icon = if self.notice.icon.is_some() { unit(32.0) + theme.space(Size::L) } else { unit(0.0) };
        let close = theme.control_height(Size::S) + theme.space(Size::L);
        let column = self.width - px_of(side + side + icon + close);
        let width = column - px_of(theme.space(Size::M));
        let natural = |mut element: AnyElement, window: &mut Window, cx: &mut App| {
            let room = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
            f32::from(element.layout_as_root(room, window, cx).width)
        };
        let title = lettered(theme)
            .font_weight(FontWeight::SEMIBOLD)
            .child(self.notice.banner.title.clone());
        let hint = Button::new("hint-width", Word::MoreBelow.text(theme.lang))
            .icon("chevron-down")
            .size(Size::Xs);
        let (title, hint, wide_answer) = measuring(window, cx, |window, cx| {
            let title = natural(title.into_any_element(), window, cx);
            let hint = natural(div().flex().child(hint).into_any_element(), window, cx);
            let wide_answer = self.notice.banner.buttons.iter().any(|button| {
                if !labels::abbreviated(&button.label) {
                    return false;
                }
                let answer = answer_button("answer-width", button, &button.label);
                let row = lettered(theme).flex().child(answer);
                natural(row.into_any_element(), window, cx) > column
            });
            (title, hint, wide_answer)
        });
        let gated = self.notice.banner.buttons.iter().any(|button| button.after_reading);
        Layout {
            compact: wide_answer || title + px_of(theme.control_height(Size::Xs)) > width
                || (gated && title + hint > width),
            icon_hint: title + hint > width,
            icon_with_caption: title + hint + width * 0.4 > width,
            ..Layout::default()
        }
    }

    pub fn place(
        &self,
        available: f32,
        reserve: f32,
        host: &dyn Host,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> Placed {
        let rem = window.rem_size();
        let line = f32::from(theme.line_height(Size::S).to_pixels(rem));
        let banner = &self.notice.banner;
        let mut layout = Layout::default();
        if banner.has_view || !banner.body.is_empty()
            || banner.buttons.iter().any(|button| labels::abbreviated(&button.label))
        {
            layout = self.heading(theme, window, cx);
        }
        let sample = if banner.has_view {
            line * 5.0
        } else if !banner.body.is_empty() {
            line * 2.0
        } else {
            0.0
        };
        let room = size(AvailableSpace::Definite(px(self.width)), AvailableSpace::MaxContent);
        let measure = |layout: Layout, host: Option<&dyn Host>, window: &mut Window, cx: &mut Context<Island>| {
            let mut card = self.draw(layout, host, theme, window, cx);
            measuring(window, cx, |window, cx| {
                f32::from(card.layout_as_root(room, window, cx).height)
            })
        };
        layout.reader = sample;
        let mut needed = measure(layout, None, window, cx);
        let shared = if self.inside_panel {
            available - reserve
        } else {
            (available - 32.0).max(1.0)
        };
        let preferred = if self.inside_panel && banner.has_view {
            shared - f32::from(theme.control_height(Size::M).to_pixels(rem))
        } else {
            shared
        };
        if needed > preferred && !layout.compact {
            layout.compact = true;
            needed = measure(layout, None, window, cx);
        }
        let limit = if self.inside_panel && needed > shared {
            available
        } else if needed > preferred {
            shared
        } else {
            preferred
        };
        let fixed = needed - sample;
        if limit - fixed < sample.min(2.0 * line) {
            layout.scroll_buttons = true;
            let head = measure(layout, None, window, cx);
            layout.reader = limit - head + sample;
        } else {
            layout.reader = limit - fixed;
        }
        let ceiling = if layout.scroll_buttons { available } else { available * 0.6 };
        layout.reader = layout.reader.min(ceiling).max(1.0);
        let height = measure(layout, Some(host), window, cx);
        Placed {
            element: self.draw(layout, Some(host), theme, window, cx),
            height,
        }
    }
}
