mod dots;

use app_kit::{
    Cut, Size, Theme, Tip,
    button::{Button, ButtonStyle},
    measuring,
};
use app_shell_core::board::plan::Plan;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, ElementId, Entity, InteractiveElement,
    IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled,
    Window, accesskit::Live, div, point, prelude::FluentBuilder, px, size,
};

use super::{
    Board, DOTS, TOOLS,
    view::Scene,
    words::{Word, pushed},
};
use dots::Dots;

const NARROW: f64 = 420.0;
const ADD_WIDE: f32 = 100.0;
const ADD_TALL: f32 = 24.0;

#[derive(IntoElement)]
struct Bar {
    board: Entity<Board>,
    pages: usize,
    status: Option<SharedString>,
}

impl RenderOnce for Bar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.board.update(cx, |board, cx| {
            let row = div().absolute().left_0().bottom_0().w_full().flex().items_center();
            if let Some(status) = self.status {
                return board.tools(row, self.pages, status, window, cx).into_any_element();
            }
            let dots = Dots::fit(self.pages, board.page, board.room.width as f32, window, cx);
            row.h(px(DOTS as f32))
                .justify_center()
                .children(board.dots(dots, window, cx))
                .into_any_element()
        })
    }
}

fn width(item: impl IntoElement, window: &mut Window, cx: &mut App) -> f32 {
    let space = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
    let mut item = item.into_any_element();
    f32::from(item.layout_as_root(space, window, cx).width).ceil()
}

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
        let board = board.filter(|board| live && !preview && board.read(cx).can_adjust());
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
                if board.upgrade().is_some_and(|board| board.read(cx).can_adjust()) {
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
        (self.is_editing || self.below() > 0.0).then(|| {
            Bar {
                board: cx.entity(),
                pages: scene.pages,
                status: self.is_editing.then(|| self.status(scene, theme)),
            }
            .into_any_element()
        })
    }

    fn tools(
        &self,
        row: gpui::Div,
        pages: usize,
        status: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        let lang = theme.lang;
        let press = |cx: &mut Context<Self>,
                     act: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let board = cx.entity().downgrade();
            move |window: &mut Window, cx: &mut gpui::App| {
                drop(board.update(cx, |board, cx| act(board, window, cx)));
            }
        };
        let is_full = self.layout.is_full();
        let word = if is_full { Word::Full } else { Word::Add };
        let add = |compact| {
            if compact {
                Button::icon_only("add", "plus", word.text(lang)).style(ButtonStyle::Plain)
            } else {
                Button::new("add", word.text(lang)).icon("plus")
            }
            .size(Size::S)
        };
        let undo = || Button::icon_only("undo", "undo-2", Word::Undo.text(lang)).size(Size::S);
        let done = || {
            Button::new("done", Word::Done.text(lang))
                .style(ButtonStyle::Primary)
                .size(Size::S)
        };
        let gap = theme.space(Size::S);
        let controls = |compact| {
            div()
                .flex()
                .gap(gap)
                .child(add(compact))
                .child(undo())
                .child(div())
                .when(pages > 1, |row| row.child(div()))
                .child(done())
        };
        let (compact, dots, tight) = measuring(window, cx, |window, cx| {
            let label = div()
                .whitespace_nowrap()
                .text_size(theme.text_size(Size::S))
                .child(status.clone());
            let wanted = width(label, window, cx);
            let mut fit = |compact| {
                let room = self.room.width as f32 - width(controls(compact), window, cx);
                let dots = Dots::fit(pages, self.page, room - wanted, window, cx);
                let tight = room < wanted + dots.width;
                (compact, dots, tight)
            };
            if self.room.width < NARROW {
                return fit(true);
            }
            let full = fit(false);
            if full.2 { fit(true) } else { full }
        });
        let add = add(compact)
            .disabled(is_full || self.kinds.is_empty())
            .expanded(
                self.adding_menu && self.menu().is_some_and(|menu| menu.read(cx).is_open()),
            )
            .on_press(press(cx, |board, window, cx| {
                let place = board.add_button.unwrap_or_else(|| {
                    let low = px(board.board_room().height as f32 - ADD_TALL);
                    Bounds::new(
                        board.origin + point(px(0.0), low),
                        size(px(ADD_WIDE), px(ADD_TALL)),
                    )
                });
                board.open_adding(place, window, cx);
            }));
        let undo = undo()
            .disabled(self.past.is_empty())
            .on_press(press(cx, |board, window, cx| {
                board.undo(cx);
                window.focus(&board.focus, cx);
            }));
        let done = done().on_press(press(cx, |board, window, cx| {
            board.edit(false, cx);
            window.focus(&board.focus, cx);
        }));
        let rem = window.rem_size();
        let tall = px(TOOLS as f32);
        let button = theme.control_height(Size::S).to_pixels(rem);
        let wraps = tight && theme.text_size(Size::S).to_pixels(rem) <= tall / 2.0;
        let top = theme.space(Size::M).to_pixels(rem).min((tall - button).max(px(0.0)));
        let track_add = cx.entity().downgrade();
        row.h(tall)
            .pt(if wraps { px(0.0) } else { top })
            .bottom((button - tall).max(px(0.0)) / 2.0)
            .gap(gap)
            .on_children_prepainted(move |children, _, cx| {
                if let Some(&bounds) = children.first() {
                    drop(track_add.update(cx, |board, _| board.add_button = Some(bounds)));
                }
            })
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
                    .text_size(theme.text_size(Size::S))
                    .text_color(theme.colors.dim)
                    .map(|made| {
                        if wraps {
                            made.line_height(tall / 2.0).line_clamp(2)
                        } else {
                            made.cut()
                        }
                    })
                    .when(tight, |made| made.tip(status.clone(), &theme))
                    .child(status),
            )
            .children(self.dots(dots, window, cx))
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
                let after = Plan::of(&target.layout, grid);
                let page = after.page_of(first);
                let names: Vec<_> = ids
                    .iter()
                    .filter(|id| {
                        target
                            .layout
                            .index(id)
                            .is_some_and(|at| after.page_of(at) == page)
                    })
                    .map(|id| self.name_of(id))
                    .collect();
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
