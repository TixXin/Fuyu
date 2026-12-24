use app_kit::{
    Lang, Radius, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    icon::{Icon, IconSource},
};
use app_shell_core::board::size::{PADDING_X, PADDING_Y};
use gpui::{
    AnyElement, App, Bounds, Context, Div, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Window,
    accesskit, div, prelude::FluentBuilder, px, size,
};

use super::{
    Board, BoardDeed,
    scaled::scaled,
    view::{Drawn, Scene},
    words::{Word, about, place, size as size_words},
};
use crate::{host::Standing, words::Word as Shared};

const LOW: f64 = 100.0;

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
        let count = scene.layout.items.len();
        let size_now = self
            .layout
            .item(id)
            .map(|item| item.size)
            .unwrap_or_default();
        let cells = (size_now.columns(), size_now.rows());
        let name = self.name_of(id);
        let is_here = self.is_editing && self.at.as_deref() == Some(id);
        let standing = self.standing(id);
        let acted = id.to_owned();
        let (asks, asks_too) = (self.asks(id, cx), self.asks(id, cx));
        let (grabs, grabs_too) = (self.grabs(id, cx), self.grabs(id, cx));
        let board = cx.entity().downgrade();
        let (left, top) = (
            self.origin.x + px(drawn.left as f32),
            self.origin.y + px(drawn.top as f32),
        );
        let bounds = Bounds::new(
            gpui::point(left, top),
            size(px(drawn.width as f32), px(drawn.height as f32)),
        );
        let border = match (is_carried, is_here) {
            (true, _) => colors.accent,
            (_, true) => colors.line_strong,
            _ => colors.line,
        };
        placed(drawn)
            .id(SharedString::from(format!("cell-{id}")))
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
            .on_a11y_action(accesskit::Action::Click, move |_, window, cx| {
                drop(board.update(cx, |board, cx| {
                    board.open_menu(Some(&acted), bounds, window, cx);
                }));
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
            .when(!self.is_editing, |made| {
                made.on_mouse_down(MouseButton::Right, asks)
                    .on_mouse_down(MouseButton::Left, grabs)
            })
            .child(self.inside(drawn, standing, theme, window, cx))
            .children(self.is_editing.then(|| {
                let shield = div().absolute().size_full().block_mouse_except_scroll();
                let shield = shield.on_mouse_down(MouseButton::Right, asks_too);
                let shield = shield.on_mouse_down(MouseButton::Left, grabs_too);
                if is_carried {
                    shield.cursor_grabbing()
                } else {
                    shield.cursor_grab()
                }
            }))
            .when(self.is_editing && !is_carried, |made| {
                made.child(self.top_strip(id, &name, theme, cx))
                    .child(self.low_strip(id, drawn, scene, theme, cx))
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
        let (board, id) = (cx.entity().downgrade(), id.to_owned());
        move |event, window, cx| {
            cx.stop_propagation();
            let place = Bounds::new(event.position, size(px(1.0), px(1.0)));
            drop(board.update(cx, |board, cx| {
                board.open_menu(Some(&id), place, window, cx);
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
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(text) = Self::state_text(standing, theme.lang) else {
            let scale = self.grid().scale;
            let content = self.piece(&drawn.id).map(|piece| {
                let host = std::rc::Rc::clone(&self.host);
                scaled(scale as f32, host.widget(&piece, window, cx))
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
                .children(content)
                .into_any_element();
        };
        let kind = self.kind_of(&drawn.id);
        let icon = match (standing, kind) {
            (Some(Standing::Starting), _) => IconSource::Name("loader-circle".into()),
            (_, Some(kind)) => kind.icon.clone(),
            (_, None) => IconSource::Name("unplug".into()),
        };
        let is_starting = standing == Some(Standing::Starting);
        let retry = kind
            .filter(|kind| kind.standing == Standing::Stuck)
            .map(|kind| {
                let (board, plugin) = (cx.entity().downgrade(), kind.plugin.clone());
                Button::new("retry", Shared::Retry.text(theme.lang))
                    .size(Size::Xs)
                    .on_press(move |_, cx| {
                        let deed = BoardDeed::Retry {
                            plugin: plugin.clone(),
                        };
                        drop(board.update(cx, |board, cx| board.tell(deed, cx)));
                    })
            });
        let name = if self.is_ready {
            self.name_of(&drawn.id)
        } else {
            SharedString::default()
        };
        div()
            .absolute()
            .size_full()
            .p(theme.space(Size::S))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(theme.space(Size::Xs))
            .text_center()
            .when(drawn.height >= LOW, |made| {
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
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_size(theme.text_size(Size::Xs))
                    .line_height(theme.line_height(Size::Xs))
                    .text_color(theme.colors.dim)
                    .child(text),
            )
            .children(retry)
            .into_any_element()
    }

    fn act(
        &self,
        id: &str,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &str, &mut Context<Self>) + 'static,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        let (board, id) = (cx.entity().downgrade(), id.to_owned());
        move |window, cx| {
            drop(board.update(cx, |board, cx| {
                act(board, &id, cx);
                window.focus(&board.focus, cx);
            }));
        }
    }

    fn pill(theme: &Theme) -> Div {
        div()
            .flex()
            .items_center()
            .min_w_0()
            .block_mouse_except_scroll()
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
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let remove = Button::icon_only("remove", "x", about(Word::Remove, name, theme.lang))
            .size(Size::Xs)
            .on_press(self.act(id, cx, |board, id, cx| board.remove(id, cx)));
        let words = Self::pill(theme)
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
            .child(Self::pill(theme).flex_none().child(remove))
            .into_any_element()
    }

    fn low_strip(
        &self,
        id: &str,
        drawn: &Drawn,
        scene: &Scene,
        theme: &Theme,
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
        let step = |forward: bool, cx: &mut Context<Self>| {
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
                .on_press(self.act(id, cx, move |board, id, cx| board.nudge(id, forward, cx)))
        };
        let resize = Button::new("size", label)
            .name(about(Word::Size, &name, lang))
            .style(ButtonStyle::Ghost)
            .size(Size::Xs)
            .disabled(!can_resize)
            .on_press(self.act(id, cx, |board, id, cx| board.next_size(id, cx)));
        let strip = Self::pill(theme)
            .flex_1()
            .justify_between()
            .child(step(false, cx))
            .child(resize)
            .child(step(true, cx));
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
