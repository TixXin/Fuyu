mod fit;

use std::time::Duration;

use app_kit::{
    Lang, Radius, Size, Theme, Tone,
    badge::Badge,
    button::Button,
    icon::Icon,
    image::{Fit, Image, Source},
    stack::Stack,
    text::Text,
    unit,
};
use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    Role, SharedString, Stateful, StatefulInteractiveElement, Styled, WeakEntity, Window, div,
    prelude::FluentBuilder, px, transparent_black,
};

use crate::{
    host::{HoverButton, HoverCover, HoverEntry},
    island::Island,
    letters::lettered,
    words::{Word, named},
};

use fit::{Action, BADGE_GAP, END, GAP, Layout};

const SIDE: f32 = 12.0;
const COVER: f32 = 28.0;
const ICON_BOX: f32 = 26.0;

pub(crate) struct Dot {
    pub turn: usize,
    pub title: SharedString,
    pub active: bool,
}

#[derive(Clone)]
pub(crate) struct CardIds {
    pub body: u64,
    pub buttons: Vec<u64>,
}

pub(crate) fn button_count(card: &HoverEntry, dual: bool) -> usize {
    card.buttons.len().min(if dual { 1 } else { 2 })
}

pub(crate) struct PeekDrawer {
    pub width: f32,
    pub height: f32,
    pub top: f32,
    pub cards: Vec<HoverEntry>,
    pub targets: Vec<CardIds>,
    pub dots: Vec<Dot>,
}

fn card_title(card: &HoverEntry, lang: Lang) -> SharedString {
    if !card.title.is_empty() {
        card.title.clone()
    } else if !card.plugin.is_empty() {
        card.plugin.clone()
    } else {
        Word::HoverPreview.shared(lang)
    }
}

fn card_label(card: &HoverEntry, lang: Lang) -> SharedString {
    let base = card_title(card, lang);
    let head: SharedString = if card.badge.is_empty() {
        base
    } else {
        format!("{base} {}", card.badge).into()
    };
    if card.plugin == card.title || card.title.is_empty() {
        head
    } else {
        named(&card.plugin, &head, lang)
    }
}

fn leading(card: &HoverEntry, index: usize, theme: &Theme) -> Option<AnyElement> {
    if let Some(cover) = &card.cover {
        let source = match cover {
            HoverCover::Key(key) => Source::Key(key.clone()),
            HoverCover::Image(image) => Source::Ready(image.clone()),
        };
        let id = SharedString::from(format!("peek-cover-{index}"));
        let name = card_title(card, theme.lang);
        let picture = Image::new(id, source, name)
            .width(COVER)
            .height(COVER)
            .fit(Fit::Cover)
            .radius(Radius::Small);
        return Some(picture.into_any_element());
    }
    let icon = card.icon.clone()?;
    let paint = if card.tone == Tone::Plain {
        Tone::Accent
    } else {
        card.tone
    };
    let made = div()
        .flex_none()
        .size(unit(ICON_BOX))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.radius(Radius::Small))
        .bg(theme.wash(paint))
        .child(Icon::new(icon).size(Size::S).paint(paint));
    Some(made.into_any_element())
}

struct ConfirmationSession {
    generation: u64,
    _activation: gpui::Subscription,
}

impl ConfirmationSession {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            generation: 0,
            _activation: cx.observe_window_activation(window, |session, window, cx| {
                if !window.is_window_active() {
                    session.generation += 1;
                    cx.notify();
                }
            }),
        }
    }
}

fn action_button(
    target: Option<u64>,
    at: usize,
    spec: &HoverButton,
    fit: Action,
    island: WeakEntity<Island>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let mut id = SharedString::from(format!("peek-btn-{at}-{}", target.unwrap_or_default()));
    if target.is_some() && spec.confirm.is_some() && window.focused(cx).is_some() {
        let session = window.use_keyed_state(id.clone(), cx, ConfirmationSession::new);
        id = format!("{id}-{}", session.read(cx).generation).into();
    }
    let made = match (&spec.icon, fit.bare) {
        (Some(icon), true) => Button::icon_only(id, icon.clone(), fit.name),
        _ => Button::new(id, fit.label)
            .name(fit.name)
            .when_some(spec.icon.clone().filter(|_| fit.icon), Button::icon),
    };
    let button = made
        .wide(true)
        .style(spec.style)
        .tone(spec.tone)
        .size(Size::Xs)
        .busy(spec.busy)
        .disabled(spec.disabled || spec.action.is_empty() || target.is_none())
        .when(target.is_some(), |button| {
            button.shortcut(spec.shortcut.clone())
        })
        .when_some(spec.confirm.clone(), Button::confirm)
        .when_some(fit.confirm_name, Button::confirm_name)
        .when(spec.confirm.is_some() && !fit.tip.is_empty(), |button| {
            button.without_tooltip()
        })
        .delay(Duration::from_secs_f64(f64::from(spec.delay_ms) / 1000.0))
        .on_press(move |window, cx| {
            if let Some(id) = target {
                drop(island.update(cx, |island, cx| {
                    island.hover_button_pressed(id, at, window, cx);
                }));
            }
        });
    div().flex_none().w(px(fit.width)).overflow_hidden().child(
        Stack::new(("peek-action", at))
            .tip(fit.tip)
            .child(app_kit::smaller(fit.scale, button)),
    )
}

#[derive(IntoElement)]
struct Card {
    entry: HoverEntry,
    targets: Option<CardIds>,
    index: usize,
    width: f32,
    dual: bool,
    has_dots: bool,
    same_title: bool,
    island: WeakEntity<Island>,
}

impl RenderOnce for Card {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let card = &self.entry;
        let title = card_title(card, theme.lang);
        let title = if self.same_title && title != card.plugin {
            named(&card.plugin, &title, theme.lang)
        } else {
            title
        };
        let fit = fit::layout(&self, &title, &theme, window, cx);
        let body = self.body(&fit, &theme);
        let count = fit.actions.len();
        let cell = match &self.targets {
            Some(ids) => format!("peek-cell-{}", ids.body),
            None => format!("peek-still-{}", self.index),
        };
        let buttons = fit.actions.into_iter().enumerate().map(|(at, action)| {
            action_button(
                self.targets.as_ref().map(|ids| ids.buttons[at]),
                at,
                &card.buttons[at],
                action,
                self.island.clone(),
                window,
                cx,
            )
        });
        div()
            .id(SharedString::from(cell))
            .role(Role::Group)
            .aria_label(title)
            .flex_none()
            .w(px(self.width))
            .h(unit(fit.height))
            .overflow_hidden()
            .flex()
            .items_center()
            .map(|row| {
                if fit.stacked {
                    row.flex_col()
                } else {
                    row.gap(unit(GAP))
                }
            })
            .child(body)
            .when(count > 0, |row| {
                row.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(unit(GAP))
                        .when(fit.stacked, |row| row.h(theme.control_height(Size::Xs)))
                        .when(!fit.stacked, |row| row.pr(unit(END)))
                        .children(buttons),
                )
            })
    }
}

impl Card {
    fn body(&self, fit: &Layout, theme: &Theme) -> Stateful<Div> {
        let card = &self.entry;
        let target = self.targets.as_ref().map(|ids| ids.body);
        let label = card_label(card, theme.lang);
        let paint = if card.tone == Tone::Plain {
            Tone::Accent
        } else {
            card.tone
        };
        let size = if fit.stacked { Size::Xs } else { Size::S };
        let head = div()
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap(unit(BADGE_GAP))
            .text_size(theme.text_size(size))
            .line_height(theme.line_height(size))
            .child(
                Text::plain("peek-title", fit.caption.clone())
                    .bold(true)
                    .lines(1),
            )
            .when(fit.badge, |head| {
                head.child(Badge::text(card.badge.clone()).paint(paint))
            });
        let words = Stack::new("peek-words")
            .grow(true)
            .gap(Size::None)
            .when(fit.clipped || self.same_title, |words| {
                words.tip(label.clone())
            })
            .child(head)
            .when(!fit.stacked && !card.body.is_empty(), |words| {
                let detail = Text::plain("peek-detail", card.body.clone())
                    .size(Size::Xs)
                    .paint(Tone::Dim)
                    .grow(true)
                    .lines(1);
                words.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(unit(GAP))
                        .when_some(
                            card.icon.clone().filter(|_| fit.inline_icon),
                            |row, icon| row.child(Icon::new(icon).size(Size::S).paint(paint)),
                        )
                        .child(detail),
                )
            });
        let (hover, focus) = (theme.colors.hover, theme.colors.focus);
        let island = self.island.clone();
        div()
            .id("peek-card")
            .role(Role::Button)
            .aria_label(label)
            .when(!card.body.is_empty(), |made| {
                made.aria_description(card.body.clone())
            })
            .when(target.is_some(), |made| made.tab_index(0))
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .map(|made| {
                if fit.stacked {
                    made.w_full()
                } else {
                    made.h_full()
                }
            })
            .px(unit(fit.padding))
            .flex()
            .items_center()
            .gap(unit(fit.gap))
            .rounded(theme.radius(Radius::Medium))
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |style| style.border_color(focus))
            .when(target.is_some(), |made| {
                made.hover(move |style| style.bg(hover)).cursor_pointer()
            })
            .when(fit.leading, |made| {
                made.children(leading(card, self.index, theme))
            })
            .child(words)
            .when_some(target, |made, id| {
                made.on_click(move |click, window, cx| {
                    cx.stop_propagation();
                    drop(island.update(cx, |island, cx| {
                        if !island.was_dragged(click) {
                            island.hover_card_pressed(id, window, cx);
                        }
                    }));
                })
            })
    }
}

fn draw_dots(dots: &[Dot], live: bool, theme: &Theme, cx: &mut Context<Island>) -> Stateful<Div> {
    let focus = theme.colors.focus;
    let items = dots.iter().map(|dot| {
        let turn = dot.turn;
        let active = dot.active;
        let fill = if active {
            theme.colors.accent
        } else {
            theme.colors.track
        };
        let width = if active { 12.0 } else { 4.0 };
        div()
            .id(SharedString::from(format!("peek-dot-{turn}")))
            .role(Role::Tab)
            .aria_label(dot.title.clone())
            .aria_selected(active)
            .when(live, |made| made.tab_index(0))
            .h(unit(10.0))
            .px(unit(3.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |style| style.border_color(focus))
            .cursor_pointer()
            .on_click(cx.listener(move |island, _, window, cx| {
                cx.stop_propagation();
                if live {
                    island.select_peek(turn, window, cx);
                }
            }))
            .child(div().w(unit(width)).h(unit(4.0)).rounded_full().bg(fill))
    });
    div()
        .id("peek-dots")
        .role(Role::TabList)
        .aria_label(Word::HoverPreview.shared(theme.lang))
        .w_full()
        .h(unit(10.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(unit(2.0))
        .children(items)
}

impl PeekDrawer {
    pub fn draw(self, theme: &Theme, cx: &mut Context<Island>) -> AnyElement {
        let live = !self.targets.is_empty();
        let dual = self.cards.len() > 1;
        let has_dots = self.dots.len() > 1;
        let same_title = dual && self.cards[0].title == self.cards[1].title;
        let gap = if dual { 8.0 } else { 0.0 };
        let width = ((self.width - 2.0 * SIDE - gap) / if dual { 2.0 } else { 1.0 }).max(0.0);
        let island = cx.entity().downgrade();
        let cards = self
            .cards
            .into_iter()
            .enumerate()
            .map(|(index, entry)| Card {
                entry,
                targets: self.targets.get(index).cloned(),
                index,
                width,
                dual,
                has_dots,
                same_title,
                island: island.clone(),
            });
        let row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(unit(gap))
            .children(cards);
        let drawer_height = (self.height - self.top).max(0.0);
        let drawer = lettered(theme)
            .id("hover-preview")
            .role(Role::Region)
            .aria_label(Word::HoverPreview.shared(theme.lang))
            .w(px(self.width))
            .h(px(drawer_height))
            .px(unit(SIDE))
            .pt(unit(if has_dots { 1.0 } else { 0.0 }))
            .pb(unit(if has_dots { 3.0 } else { 4.0 }))
            .flex()
            .flex_col()
            .map(|made| {
                if has_dots {
                    made.justify_between()
                } else {
                    made.justify_center()
                }
            })
            .border_t_1()
            .border_color(theme.colors.line)
            .child(row)
            .when(has_dots, |made| {
                made.child(draw_dots(&self.dots, live, theme, cx))
            });
        div()
            .w(px(self.width))
            .h(px(self.height))
            .pt(px(self.top))
            .child(drawer)
            .into_any_element()
    }
}
