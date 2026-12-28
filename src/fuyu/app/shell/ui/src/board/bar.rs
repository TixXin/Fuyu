use app_kit::{
    Radius, Size, Theme,
    button::{Button, ButtonStyle},
};
use app_shell_core::board::plan::Plan;
use gpui::{
    AnyElement, App, Bounds, Context, ElementId, Entity, InteractiveElement, IntoElement,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Window, accesskit::Live,
    div, point, prelude::FluentBuilder, px, size,
};

use super::{
    Board, DOTS, TOOLS,
    view::Scene,
    words::{Word, page as page_words, pushed},
};

const NARROW: f64 = 420.0;
const DOT: f32 = 6.0;
const ADD_WIDE: f32 = 100.0;
const ADD_TALL: f32 = 24.0;

impl Board {
    pub fn adjust_button(
        id: &'static str,
        board: Option<&Entity<Self>>,
        preview: bool,
        press: impl Fn(&mut Window, &mut App) + 'static,
        cx: &App,
    ) -> AnyElement {
        let lang = Theme::of(cx).lang;
        let live = app_kit::lively(cx);
        let board = board.filter(|board| live && !preview && !board.read(cx).is_picture());
        let id = board.map_or_else(|| id.into(), |board| ElementId::from((id, board.entity_id())));
        let button = if board.is_some_and(|board| board.read(cx).is_editing()) {
            Button::icon_only(id, "check", Word::FinishEditing.text(lang)).style(ButtonStyle::Primary)
        } else {
            Button::icon_only(id, "layout-grid", Word::Edit.text(lang))
        };
        let Some(board) = board else {
            return button.disabled(live).into_any_element();
        };
        let board = board.downgrade();
        button
            .on_press(move |window, cx| {
                if board.upgrade().is_some() {
                    press(window, cx);
                }
            })
            .into_any_element()
    }

    pub(super) fn bar(
        &self,
        scene: &Scene,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let row = div()
            .absolute()
            .left_0()
            .bottom_0()
            .w_full()
            .flex()
            .items_center();
        if self.is_editing {
            let row = row.h(px(TOOLS as f32)).pt(theme.space(Size::M));
            return Some(self.tools(row, scene, theme, cx).into_any_element());
        }
        (self.below() > 0.0).then(|| {
            row.h(px(DOTS as f32))
                .justify_center()
                .children(self.dots(scene, theme, cx))
                .into_any_element()
        })
    }

    fn dots(&self, scene: &Scene, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pages = scene.pages;
        if pages < 2 {
            return None;
        }
        let dot = |at: usize, cx: &mut Context<Self>| {
            let is_here = at == self.page;
            let colors = theme.colors;
            div()
                .id(("dot", at))
                .when(!self.is_picture(), |made| {
                    made.role(Role::Tab)
                        .aria_label(page_words(at + 1, pages, theme.lang))
                        .aria_selected(is_here)
                        .focusable()
                        .tab_stop(is_here)
                        .focus_visible(|style| style.border_color(colors.focus))
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.hover).border_color(colors.edge_over))
                        .on_click(cx.listener(move |board, _, _, cx| {
                            cx.stop_propagation();
                            board.turn_to(at, cx);
                        }))
                })
                .size(px(DOTS as f32))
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
        let dots: Vec<_> = (0..pages).map(|at| dot(at, cx)).collect();
        let row = div().id("pages").when(!self.is_picture(), |made| made.role(Role::TabList)).flex().flex_none();
        Some(row.children(dots).into_any_element())
    }

    fn tools(
        &self,
        row: gpui::Div,
        scene: &Scene,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let lang = theme.lang;
        let is_narrow = self.room.width < NARROW;
        let press = |cx: &mut Context<Self>,
                     act: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let board = cx.entity().downgrade();
            move |window: &mut Window, cx: &mut gpui::App| {
                drop(board.update(cx, |board, cx| act(board, window, cx)));
            }
        };
        let is_full = self.layout.is_full();
        let word = if is_full { Word::Full } else { Word::Add };
        let add = if is_narrow {
            Button::icon_only("add", "plus", word.text(lang)).style(ButtonStyle::Plain)
        } else {
            Button::new("add", word.text(lang)).icon("plus")
        };
        let add = add
            .size(Size::S)
            .disabled(is_full || self.kinds.is_empty())
            .expanded(self.menu_for.is_none() && self.menu().is_some_and(|menu| menu.read(cx).is_open()))
            .on_press(press(cx, |board, window, cx| {
                let low = px(board.room.height as f32 - ADD_TALL);
                let place = Bounds::new(
                    board.origin + point(px(0.0), low),
                    size(px(ADD_WIDE), px(ADD_TALL)),
                );
                board.open_adding(place, window, cx);
            }));
        let undo = Button::icon_only("undo", "undo-2", Word::Undo.text(lang))
            .size(Size::S)
            .disabled(self.past.is_empty())
            .on_press(press(cx, |board, window, cx| {
                board.undo(cx);
                window.focus(&board.focus, cx);
            }));
        let done = Button::new("done", Word::Done.text(lang))
            .style(ButtonStyle::Primary)
            .size(Size::S)
            .on_press(press(cx, |board, window, cx| {
                board.edit(false, cx);
                window.focus(&board.focus, cx);
            }));
        let status = self.status(scene, theme);
        row.gap(theme.space(Size::S))
            .child(add)
            .child(undo)
            .child(
                div()
                    .id("status")
                    .role(Role::Status)
                    .aria_label(status.clone())
                    .a11y_synthetic_children(|tree| tree.parent_node().set_live(Live::Polite))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(theme.text_size(Size::S))
                    .text_color(theme.colors.dim)
                    .when(!is_narrow, |made| made.child(status)),
            )
            .children(self.dots(scene, theme, cx))
            .child(done)
    }

    pub(super) fn status(&self, scene: &Scene, theme: &Theme) -> SharedString {
        let lang = theme.lang;
        if let (Some(carry), Some(target)) = (&self.hand.carry, self.target()) {
            let grid = self.grid();
            if target.fresh && target.page > 0 {
                return Word::NewPage.shared(lang);
            }
            let ids = carry.lifted.pushed(&target, grid);
            if let Some(first) = ids.first().and_then(|id| target.layout.index(id)) {
                let page = Plan::of(&target.layout, grid).page_of(first);
                let names: Vec<_> = ids.iter().map(|id| self.name_of(id)).collect();
                return pushed(&names, page + 1, lang);
            }
            return self.describe_in(&scene.layout, &carry.id, lang);
        }
        if self.said.is_empty() && !self.layout.items.is_empty() {
            Word::EditHint.shared(lang)
        } else {
            self.said.clone()
        }
    }
}
