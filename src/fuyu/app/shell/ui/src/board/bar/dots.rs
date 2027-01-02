use app_kit::{Radius, Reached, Size, Theme};
use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::{Board, DOTS, width};
use crate::board::words::page as page_words;

const DOT: f32 = 6.0;
const STEP: f32 = DOTS as f32;

pub(super) struct Dots {
    pages: usize,
    count: usize,
    number: Option<Div>,
    pub(super) width: f32,
}

impl Dots {
    pub(super) fn fit(
        pages: usize,
        here: usize,
        room: f32,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let count = if pages < 2 { 0 } else { pages };
        let all = Self {
            pages,
            count,
            number: None,
            width: count as f32 * STEP,
        };
        if count <= 3 || all.width <= room {
            return all;
        }
        let theme = Theme::of(cx);
        let rem = window.rem_size();
        let font = theme.text_size(Size::S).to_pixels(rem).min(px(14.0));
        let text = |at| {
            div()
                .font_family(theme.mono.clone())
                .text_size(font)
                .line_height(px(STEP))
                .whitespace_nowrap()
                .text_color(theme.colors.dim)
                .child(format!("{at}/{pages}"))
        };
        let wide = width(text(pages), window, cx);
        let caption = wide + f32::from(theme.space(Size::S).to_pixels(rem));
        let count = (((room - caption) / STEP) as usize).max(3);
        let width = caption + count as f32 * STEP;
        if width >= all.width {
            return all;
        }
        Self {
            pages,
            count,
            number: Some(text(here + 1).w(px(wide)).text_right().flex_none()),
            width,
        }
    }
}

impl Board {
    pub(super) fn dots(
        &self,
        dots: Dots,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Dots { pages, count, number, .. } = dots;
        if count == 0 {
            return None;
        }
        let theme = Theme::of(cx);
        let start = self.page.saturating_sub(count / 2).min(pages - count);
        let focus = (!self.is_picture()).then(|| {
            let key = ("board-current-page", cx.entity_id());
            let state = window.use_keyed_state(key, cx, |_, cx| cx.focus_handle().tab_stop(true));
            state.read(cx).clone()
        });
        let dot = |at: usize, cx: &mut Context<Self>| {
            let is_here = at == self.page;
            let colors = theme.colors;
            div()
                .id(("dot", at))
                .when_some(focus.as_ref(), |made, focus| {
                    let current = focus.clone();
                    made.role(Role::Tab)
                        .aria_label(page_words(at + 1, pages, theme.lang))
                        .aria_selected(is_here)
                        .aria_position_in_set(at + 1)
                        .aria_size_of_set(pages)
                        .map(|made| {
                            if is_here {
                                made.track_focus(focus)
                            } else {
                                made.focusable().tab_stop(false)
                            }
                        })
                        .focus_visible(|style| style.border_color(colors.focus))
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.hover).border_color(colors.edge_over))
                        .on_activate(cx.listener(move |board, _, window, cx| {
                            cx.stop_propagation();
                            board.turn_to(at, cx);
                            window.focus(&current, cx);
                        }))
                })
                .flex_none()
                .size(px(STEP))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme.radius(Radius::Small))
                .border_1()
                .border_color(gpui::transparent_black())
                .child(div().size(px(DOT)).rounded_full().bg(if is_here {
                    colors.text
                } else {
                    colors.faint
                }))
        };
        let row = div()
            .id("pages")
            .when(!self.is_picture(), |made| made.role(Role::TabList))
            .when_some(focus.clone(), |made, current| {
                made.on_key_down(cx.listener(move |board, event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.modifiers.modified()
                        || board.menu().is_some_and(|menu| menu.read(cx).is_open())
                    {
                        return;
                    }
                    let next = match event.keystroke.key.as_str() {
                        "left" => board.page.checked_sub(1),
                        "right" => (board.page + 1 < pages).then_some(board.page + 1),
                        "home" => (board.page > 0).then_some(0),
                        "end" => (board.page + 1 < pages).then_some(pages - 1),
                        _ => return,
                    };
                    cx.stop_propagation();
                    if let Some(page) = next {
                        board.turn_to(page, cx);
                        window.focus(&current, cx);
                    }
                }))
            })
            .flex()
            .flex_none()
            .children((start..start + count).map(|at| dot(at, cx)));
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(theme.space(Size::S))
                .children(number)
                .child(row)
                .into_any_element(),
        )
    }
}
