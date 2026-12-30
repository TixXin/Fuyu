use app_kit::{Size, Theme, badge::measuring, button::Button, unit};
use gpui::{
    AnyElement, App, AvailableSpace, Context, Div, FontWeight, IntoElement, ParentElement,
    SharedString, Styled, Window, div, px, relative, size,
};

use super::{Answer, AnswerKey, Card, Reason, answer_button, close_name, labels};
use crate::{host::{AnswerOutcome, Host}, island::Island, letters::lettered, words::Word};

#[derive(Default)]
pub(super) struct Layout {
    pub reader: f32,
    pub icon_hint: bool,
    pub icon_with_caption: bool,
    pub compact: bool,
    pub scroll_buttons: bool,
    pub close_action: Option<String>,
    pub close_name: SharedString,
    pub close_detail: Option<Detail>,
    pub answers: Vec<Choice>,
    pub tall: bool,
}

pub(super) struct Choice {
    pub name: String,
    pub label: String,
    pub width: Option<f32>,
    pub preview: Option<Detail>,
    pub confirmation: Option<Detail>,
    pub question_above: bool,
}

pub(super) struct Detail {
    text: SharedString,
    width: f32,
    wraps: bool,
}

impl Detail {
    pub fn draw(&self, theme: &Theme) -> Div {
        div()
            .ml_auto()
            .flex_none()
            .w(px(self.width))
            .text_right()
            .text_size(theme.text_size(Size::Xs))
            .line_height(theme.line_height(Size::Xs))
            .text_color(theme.colors.dim)
            .child(self.text.clone())
    }
}

pub(crate) struct Placed {
    pub element: AnyElement,
    pub height: f32,
}

struct Measure<'a> {
    theme: &'a Theme,
    keys: &'a [AnswerKey],
    window: &'a mut Window,
    cx: &'a mut App,
}

impl Measure<'_> {
    fn natural(&mut self, row: Div) -> f32 {
        let room = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        f32::from(row.into_any_element().layout_as_root(room, self.window, self.cx).width)
    }

    fn answer(&mut self, index: usize, button: &Answer, label: &str) -> f32 {
        let answer = answer_button("answer-width", button, label, self.keys.get(index));
        self.natural(lettered(self.theme).flex().child(answer)).ceil() + 1.0
    }

    fn detail(&mut self, text: SharedString, width: f32) -> Option<Detail> {
        if width < 1.0 || text.is_empty() {
            return None;
        }
        let line = self.theme.line_height(Size::Xs);
        let theme = self.theme;
        let words = || lettered(theme)
            .text_size(theme.text_size(Size::Xs))
            .line_height(line)
            .child(text.clone());
        let natural = self.natural(words()).ceil() + 2.0;
        if natural > width {
            let room = size(AvailableSpace::Definite(px(width)), AvailableSpace::MaxContent);
            let mut row = words().w(px(width)).into_any_element();
            let height = row.layout_as_root(room, self.window, self.cx).height;
            if height > line.to_pixels(self.window.rem_size()) * 2.0 + px(1.0) {
                return None;
            }
        }
        Some(Detail { text, width: natural.min(width), wraps: natural > width })
    }

    fn confirmation(&mut self, name: &str, width: f32) -> Option<Detail> {
        let again = Reason::Confirm.text(self.theme.lang);
        let both = if name.is_empty() { again.to_owned() } else { format!("{name} · {again}") };
        self.detail(both.into(), width).filter(|detail| !detail.wraps)
            .or_else(|| self.detail(name.to_owned().into(), width))
    }

    fn choice(
        &mut self,
        buttons: &[Answer],
        index: usize,
        (name, normal, question): (String, f32, f32),
        available: f32,
        room: f32,
    ) -> Choice {
        let button = &buttons[index];
        let label = if normal > available {
            labels::excerpt(index, buttons, |text| self.answer(index, button, text) <= available)
        } else {
            name.clone()
        };
        let preview = if label != name { self.detail(name.clone().into(), room) } else { None };
        let mut choice = Choice {
            name, label, preview, width: None, confirmation: None, question_above: false,
        };
        if button.confirm.is_empty() {
            return choice;
        }
        choice.width = Some(normal.max(question).min(available).max(1.0));
        if question > available
            && let Some(detail) = self.detail(button.confirm.clone().into(), room)
        {
            choice.question_above = true;
            choice.confirmation = Some(detail);
        } else {
            choice.confirmation = self.confirmation(&choice.name, room).or_else(|| {
                if choice.label != choice.name
                    && let Some(detail) = self.detail(choice.label.clone().into(), room)
                {
                    return Some(detail);
                }
                let excerpt = labels::excerpt(index, buttons, |text| {
                    self.detail(text.to_owned().into(), room).is_some()
                });
                self.detail(excerpt.into(), room)
            });
        }
        choice
    }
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
    fn heading(
        &self,
        action: Option<String>,
        compact: bool,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> Layout {
        let rem = window.rem_size();
        let px_of = |length: gpui::Rems| f32::from(length.to_pixels(rem));
        let banner = &self.notice.banner;
        let buttons = &banner.buttons;
        let (close_name, explicit) = close_name(buttons, action.as_deref(), theme.lang);
        measuring(window, cx, |window, cx| {
            let mut measure = Measure { theme, keys: &self.scroll.keys, window, cx };
            let title = lettered(theme)
                .font_weight(FontWeight::SEMIBOLD)
                .child(banner.title.clone());
            let hint = Button::new("hint-width", Word::MoreBelow.text(theme.lang))
                .icon("chevron-down")
                .size(Size::Xs);
            let title = measure.natural(title);
            let hint = measure.natural(div().flex().child(hint));
            let icon_width = |id, icon, size| {
                div().flex().child(Button::icon_only(id, icon, "").size(size))
            };
            let close = measure.natural(icon_width("close-width", "x", Size::S));
            let side = if self.inside_panel { theme.space(Size::L) } else { unit(18.0) };
            let icon = self.notice.icon.is_some();
            let column = self.width - px_of(side + side + theme.space(Size::L)) - close
                - if icon { px_of(unit(32.0) + theme.space(Size::L)) } else { 0.0 };
            let width = column - px_of(theme.space(Size::M));
            let sizes: Vec<_> = buttons.iter().enumerate().map(|(index, button)| {
                let name = labels::name(button);
                let label = measure.answer(index, button, &name);
                let question = if button.confirm.is_empty() { 0.0 } else { measure.answer(index, button, &button.confirm) };
                (name, label, question)
            }).collect();
            let gated = buttons.iter().any(|button| button.after_reading);
            let compact = compact || sizes.iter().any(|&(_, label, question)| label.max(question) > column)
                || ((banner.has_view || !banner.body.is_empty())
                    && (title + px_of(theme.control_height(Size::Xs)) > width || (gated && title + hint > width)));
            let gap = px_of(theme.space(if compact { Size::Xs } else { Size::M }));
            let side = if self.inside_panel { theme.space(Size::M) } else { unit(12.0) };
            let available = if compact { self.width - px_of(side + side) } else { column };
            let mut heading = available;
            if compact {
                heading -= close + gap;
                if icon {
                    heading -= px_of(theme.control_height(Size::Xs)) + gap;
                }
            }
            let icon_hint = title + hint > width;
            let icon_with_caption = title + hint + width * 0.4 > width;
            if self.has_more {
                let below = if icon_hint || icon_with_caption {
                    measure.natural(icon_width("below-width", "chevron-down", Size::Xs))
                } else {
                    hint
                };
                heading -= below + gap;
            }
            let keep = title.min(px_of(theme.text_size(Size::M)) * 6.0);
            let room = (heading - gap - keep - 3.0).floor();
            let close_detail = if explicit {
                measure.detail(close_name.clone(), room)
            } else {
                None
            };
            let answers: Vec<_> = sizes.into_iter().enumerate()
                .map(|(index, size)| measure.choice(buttons, index, size, available, room))
                .collect();
            let tall = close_detail.iter().chain(answers.iter().flat_map(|choice| {
                choice.confirmation.iter().chain(choice.preview.iter())
            })).any(|detail| detail.wraps);
            Layout {
                compact,
                icon_hint,
                icon_with_caption,
                close_action: action,
                close_name,
                close_detail,
                answers,
                tall,
                ..Layout::default()
            }
        })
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
        let queued = labels::actions(self.notice);
        let card = Card { notice: &queued, ..*self };
        let free = matches!(self.answered, None | Some(Some(AnswerOutcome::NotQueued)));
        let action = free.then(|| host.dismiss_action(&queued.banner)).flatten();
        let mut layout = self.heading(action, false, theme, window, cx);
        let sample = if banner.has_view {
            line * 5.0
        } else if !banner.body.is_empty() {
            line * 2.0
        } else {
            0.0
        };
        let room = size(AvailableSpace::Definite(px(self.width)), AvailableSpace::MaxContent);
        let measure = |layout: &Layout, host: Option<&dyn Host>, window: &mut Window, cx: &mut Context<Island>| {
            let mut card = card.draw(layout, host, theme, window, cx);
            measuring(window, cx, |window, cx| {
                f32::from(card.layout_as_root(room, window, cx).height)
            })
        };
        layout.reader = sample;
        let mut needed = measure(&layout, None, window, cx);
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
            layout = self.heading(layout.close_action.take(), true, theme, window, cx);
            layout.reader = sample;
            needed = measure(&layout, None, window, cx);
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
            let head = measure(&layout, None, window, cx);
            layout.reader = limit - head + sample;
        } else {
            layout.reader = limit - fixed;
        }
        let ceiling = if layout.scroll_buttons { available } else { available * 0.6 };
        layout.reader = layout.reader.min(ceiling).max(1.0);
        let height = measure(&layout, Some(host), window, cx);
        Placed {
            element: card.draw(&layout, Some(host), theme, window, cx),
            height,
        }
    }
}
