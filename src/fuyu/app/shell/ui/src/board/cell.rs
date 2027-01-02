mod release;

use std::rc::Rc;

use app_kit::{
    Lang, Radius, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    icon::{Icon, IconSource},
    preview::Preview,
    text::Text,
    unit,
};
use app_shell_core::board::size::{PADDING_X, PADDING_Y, WidgetSize};
use gpui::{
    AnyElement, App, Bounds, Context, Div, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Window,
    accesskit, div, prelude::FluentBuilder, px, size,
};

use super::{
    Board, BoardDeed,
    view::{Drawn, Scene},
    words::{Word, about, place, size as size_words},
};
use crate::{
    host::{RetryOffer, Standing},
    words::Word as Shared,
};

pub(super) fn placed(drawn: &Drawn) -> Div {
    div()
        .absolute()
        .left(px(drawn.left as f32))
        .top(px(drawn.top as f32))
        .w(px(drawn.width as f32))
        .h(px(drawn.height as f32))
}

impl Board {
    pub(super) fn cell(
        &self,
        drawn: &Drawn,
        scene: &Scene,
        is_walked: bool,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (id, lang, colors) = (drawn.id.as_str(), theme.lang, theme.colors);
        let is_carried = self.hand.carried() == Some(id);
        let strips = self.is_editing && !is_carried;
        let count = scene.layout.items.len();
        let size_now = self
            .layout
            .item(id)
            .map(|item| item.size)
            .unwrap_or_default();
        let cells = (size_now.columns(), size_now.rows());
        let name = self.name_of(id);
        let target = self.menu_target(id);
        let key = target.as_ref().map_or_else(
            || SharedString::from(format!("cell-{id}")),
            |target| target.key.clone(),
        );
        let is_here = self.is_editing && self.at.as_deref() == Some(id);
        let standing = self.standing(id);
        let files = target.as_ref().and_then(|target| {
            if self.is_editing || standing != Some(Standing::Ready) {
                return None;
            }
            let source = self.painted_source(target)?;
            Some(scene.files.card(target.clone(), source))
        });
        let border = match (is_carried, is_here) {
            (true, _) => colors.accent,
            (_, true) => colors.line_strong,
            _ => colors.line,
        };
        placed(drawn)
            .id(key)
            .role(Role::ListItem)
            .aria_label(place(&name, drawn.index + 1, count, cells, lang))
            .aria_position_in_set(drawn.index + 1)
            .aria_size_of_set(count)
            .when_some(Self::state_text(standing, lang), |made, text| {
                made.aria_description(text)
            })
            .when(is_here, |made| {
                made.aria_active_descendant().aria_selected(true)
            })
            .when_some(target, |made, target| {
                let board = cx.entity().downgrade();
                made.key_context(target.context())
                    .on_a11y_action(accesskit::Action::Click, move |_, window, cx| {
                        drop(board.update(cx, |board, cx| {
                            let place = target.place(board);
                            board.open_menu(Some(target.clone()), place, window, cx);
                        }));
                    })
            })
            .rounded(theme.radius(Radius::Large))
            .overflow_hidden()
            .border_1()
            .border_color(border)
            .bg(if is_carried {
                colors.popup
            } else {
                colors.card
            })
            .when(!self.is_picture() && !self.is_editing, |made| {
                made.on_mouse_down(MouseButton::Right, self.asks(id, cx))
                    .on_mouse_down(MouseButton::Left, self.grabs(id, cx))
            })
            .children(files)
            .child(self.inside(drawn, standing, strips, theme, window, cx))
            .children(self.is_editing.then(|| {
                let shield = div().absolute().size_full().block_mouse_except_scroll();
                let shield = shield.on_mouse_down(MouseButton::Right, self.asks(id, cx));
                let shield = shield.on_mouse_down(MouseButton::Left, self.grabs(id, cx));
                if is_carried {
                    shield.cursor_grabbing()
                } else {
                    shield.cursor_grab()
                }
            }))
            .when(strips, |made| {
                let buttons = release::Buttons::new(self, id, window, cx);
                made.child(self.top_strip(id, &name, theme, &buttons, cx))
                    .child(self.low_strip(id, drawn, scene, theme, &buttons, cx))
            })
            .when(is_here && is_walked, |made| {
                let ring = div()
                    .absolute()
                    .size_full()
                    .rounded(theme.radius(Radius::Large));
                made.child(ring.border_2().border_color(colors.focus))
            })
            .into_any_element()
    }

    fn asks(
        &self,
        id: &str,
        cx: &Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + use<> {
        let (board, target) = (cx.entity().downgrade(), self.menu_target(id));
        move |event, window, cx| {
            let Some(target) = &target else { return };
            cx.stop_propagation();
            let place = Bounds::new(event.position, size(px(1.0), px(1.0)));
            drop(board.update(cx, |board, cx| {
                board.open_menu(Some(target.clone()), place, window, cx);
            }));
        }
    }

    fn grabs(
        &self,
        id: &str,
        cx: &Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + use<> {
        let (board, id) = (cx.entity().downgrade(), id.to_owned());
        move |event, window, cx| {
            drop(board.update(cx, |board, cx| {
                if board.is_editing {
                    window.focus(&board.focus, cx);
                }
                board.grab(&id, event.position, cx);
            }));
        }
    }

    fn standing(&self, id: &str) -> Option<Standing> {
        match self.kind_of(id) {
            Some(kind) => Some(kind.standing),
            None => (!self.is_ready).then_some(Standing::Starting),
        }
    }

    fn state_text(standing: Option<Standing>, lang: Lang) -> Option<&'static str> {
        match standing {
            Some(Standing::Ready) => None,
            Some(Standing::Starting) => Some(Shared::Starting.text(lang)),
            Some(Standing::Stuck) => Some(Shared::Stuck.text(lang)),
            None => Some(Word::Gone.text(lang)),
        }
    }

    fn inside(
        &self,
        drawn: &Drawn,
        standing: Option<Standing>,
        strips: bool,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(text) = Self::state_text(standing, theme.lang) else {
            let scale = self.grid().scale;
            let content = self.piece(&drawn.id).map(|piece| {
                let host = std::rc::Rc::clone(&self.host);
                let room = piece.room;
                let draw = move |window: &mut Window, cx: &mut App| host.widget(&piece, window, cx);
                let widget = if self.is_editing {
                    let rem = f32::from(unit(1.0).to_pixels(window.rem_size()));
                    let bounds = (room.width / rem, room.height / rem);
                    Preview::new("widget-preview", self.name_of(&drawn.id), bounds, draw)
                        .into_any_element()
                } else {
                    draw(window, cx)
                };
                app_kit::smaller(scale as f32, widget)
            });
            let (width, height) = (
                drawn.width - 2.0 * PADDING_X * scale,
                drawn.height - 2.0 * PADDING_Y * scale,
            );
            return div()
                .absolute()
                .left(px((PADDING_X * scale) as f32 - 1.0))
                .top(px((PADDING_Y * scale) as f32 - 1.0))
                .w(px(width as f32))
                .h(px(height as f32))
                .overflow_hidden()
                .on_drop(|_: &gpui::ExternalPaths, _, _| {})
                .children(content)
                .into_any_element();
        };
        let small = self
            .layout
            .item(&drawn.id)
            .is_some_and(|item| item.size == WidgetSize::S);
        let text = match (small, standing) {
            (true, None) => Word::GoneShort.text(theme.lang),
            (true, Some(Standing::Stuck)) => Word::StuckShort.text(theme.lang),
            _ => text,
        };
        let kind = self.kind_of(&drawn.id);
        let icon = match (standing, kind) {
            (Some(Standing::Starting), _) => IconSource::Name("loader-circle".into()),
            (_, Some(kind)) => kind.icon.clone(),
            (_, None) => IconSource::Name("unplug".into()),
        };
        let is_starting = standing == Some(Standing::Starting);
        let retry = kind
            .filter(|kind| !self.is_editing && kind.standing == Standing::Stuck)
            .and_then(|kind| match self.host.widget_retry(kind, cx) {
                RetryOffer::Legacy => {
                    let (board, plugin) = (cx.entity().downgrade(), kind.plugin.clone());
                    Some(
                        Button::new("retry", Shared::Retry.text(theme.lang))
                            .size(Size::Xs)
                            .on_press(move |_, cx| {
                                let deed = BoardDeed::Retry {
                                    plugin: plugin.clone(),
                                };
                                drop(board.update(cx, |board, cx| board.tell(deed, cx)));
                            }),
                    )
                }
                RetryOffer::Ready(action) => {
                    let board = cx.entity().downgrade();
                    let (card_id, plugin) = (drawn.id.clone(), kind.plugin.clone());
                    Some(
                        Button::new(("retry", action.id()), Shared::Retry.text(theme.lang))
                            .size(Size::Xs)
                            .on_press(move |window, cx| {
                                let live = board
                                    .read_with(cx, |board, _| {
                                        !board.is_picture()
                                            && board.is_shown
                                            && !board.is_editing
                                            && board
                                                .layout
                                                .item(&card_id)
                                                .is_some_and(|item| item.plugin == plugin.as_ref())
                                    })
                                    .unwrap_or(false);
                                if live {
                                    action.run(window, cx);
                                }
                            }),
                    )
                }
                RetryOffer::Unavailable => None,
            });
        let name = if !strips && (self.is_ready || self.is_editing) {
            self.name_of(&drawn.id)
        } else {
            SharedString::default()
        };
        let rem = window.rem_size();
        let gap = theme.space(Size::Xs).to_pixels(rem);
        let control = theme.control_height(Size::Xs).to_pixels(rem);
        let inset = if strips {
            gap + control + px(2.0)
        } else {
            px(0.0)
        };
        let room = px(drawn.height as f32 - 2.0) - inset * 2.0;
        let mut needed = theme.line_height(Size::Xs).to_pixels(rem);
        if !name.is_empty() {
            needed += theme.line_height(Size::M).to_pixels(rem) + gap;
        }
        if retry.is_some() {
            needed += control + gap;
        }
        let with_icon = needed + theme.icon_size(Size::M).to_pixels(rem) + gap;
        div()
            .absolute()
            .top(inset)
            .bottom(inset)
            .left_0()
            .right_0()
            .px(theme.space(if small { Size::Xs } else { Size::S }))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(gap)
            .text_center()
            .when(room >= with_icon + gap * 2.0, |made| {
                made.child(
                    Icon::new(icon)
                        .size(Size::M)
                        .paint(Tone::Dim)
                        .spin(is_starting),
                )
            })
            .when(!name.is_empty(), |made| {
                made.child(div().max_w_full().truncate().child(name))
            })
            .child(Text::plain("status", text).size(Size::Xs).paint(Tone::Dim))
            .children(retry)
            .into_any_element()
    }

    fn act(
        buttons: &Rc<release::Buttons>,
        act: impl Fn(&mut Self, &str, &mut Context<Self>) + 'static,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        let buttons = buttons.clone();
        move |window, cx| {
            drop(buttons.board.update(cx, |board, cx| {
                let Some(id) = buttons.accept(board, window, cx) else {
                    return;
                };
                act(board, id, cx);
                window.focus(&board.focus, cx);
            }));
        }
    }

    fn pill(&self, id: &str, theme: &Theme, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .min_w_0()
            .block_mouse_except_scroll()
            .on_mouse_down(MouseButton::Right, self.asks(id, cx))
            .rounded(theme.radius(Radius::Medium))
            .bg(theme.colors.popup)
            .border_1()
            .border_color(theme.colors.line)
    }

    fn top_strip(
        &self,
        id: &str,
        name: &SharedString,
        theme: &Theme,
        buttons: &Rc<release::Buttons>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let remove = Button::icon_only("remove", "x", about(Word::Remove, name, theme.lang))
            .size(Size::Xs)
            .on_press(Self::act(buttons, Board::remove));
        let words = self.pill(id, theme, cx)
            .flex_1()
            .h(theme.control_height(Size::Xs))
            .px(theme.space(Size::S))
            .text_size(theme.text_size(Size::S))
            .line_height(theme.line_height(Size::S))
            .child(div().min_w_0().truncate().child(name.clone()));
        div()
            .absolute()
            .top(theme.space(Size::Xs))
            .left(theme.space(Size::Xs))
            .right(theme.space(Size::Xs))
            .flex()
            .items_center()
            .justify_between()
            .gap(theme.space(Size::Xs))
            .child(words)
            .child(buttons.track(self.pill(id, theme, cx)).flex_none().child(remove))
            .into_any_element()
    }

    fn low_strip(
        &self,
        id: &str,
        drawn: &Drawn,
        scene: &Scene,
        theme: &Theme,
        buttons: &Rc<release::Buttons>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lang = theme.lang;
        let name = self.name_of(id);
        let size = self
            .layout
            .item(id)
            .map(|item| item.size)
            .unwrap_or_default();
        let can_resize = size.next(&self.sizes_of(id)).is_some();
        let label = size_words((size.columns(), size.rows()));
        let step = |forward: bool| {
            let (key, icon, word, is_last) = if forward {
                (
                    "later",
                    "chevron-right",
                    Word::Later,
                    drawn.index + 1 == scene.layout.items.len(),
                )
            } else {
                ("earlier", "chevron-left", Word::Earlier, drawn.index == 0)
            };
            Button::icon_only(key, icon, about(word, &name, lang))
                .size(Size::Xs)
                .disabled(is_last)
                .on_press(Self::act(buttons, move |board, id, cx| board.nudge(id, forward, cx)))
        };
        let resize = Button::new("size", label)
            .name(about(Word::Size, &name, lang))
            .style(ButtonStyle::Ghost)
            .size(Size::Xs)
            .disabled(!can_resize)
            .on_press(Self::act(buttons, Board::next_size));
        let strip = buttons.track(self.pill(id, theme, cx))
            .flex_1()
            .justify_between()
            .child(step(false))
            .child(resize)
            .child(step(true));
        div()
            .absolute()
            .bottom(theme.space(Size::Xs))
            .left(theme.space(Size::Xs))
            .right(theme.space(Size::Xs))
            .flex()
            .child(strip)
            .into_any_element()
    }
}
