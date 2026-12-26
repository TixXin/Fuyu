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

pub(crate) struct PeekDrawer {
    pub width: f32,
    pub height: f32,
    pub top: f32,
    pub cards: Vec<HoverEntry>,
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
    if card.body.is_empty() {
        head
    } else {
        named(&head, &card.body, lang)
    }
}

fn leading(card: &HoverEntry, index: usize, theme: &Theme) -> Option<AnyElement> {
    if let Some(cover) = &card.cover {
        let source = match cover {
            HoverCover::Key(key) => Source::Key(key.clone()),
            HoverCover::Image(image) => Source::Ready(image.clone()),
        };
        let id = SharedString::from(format!("peek-cover-{}-{index}", card.key));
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

fn action_button(
    card_key: &SharedString,
    at: usize,
    spec: &HoverButton,
    fit: Action,
    island: WeakEntity<Island>,
) -> Div {
    let key = card_key.clone();
    let action = spec.action.clone();
    let id = SharedString::from(format!("peek-btn-{at}-{}:{key}{action}", key.len()));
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
        .disabled(spec.disabled)
        .shortcut(spec.shortcut.clone())
        .when_some(spec.confirm.clone(), Button::confirm)
        .delay(Duration::from_secs_f64(f64::from(spec.delay_ms) / 1000.0))
        .on_press(move |window, cx| {
            drop(island.update(cx, |island, cx| {
                island.hover_button_pressed(&key, &action, window, cx);
            }));
        });
    div()
        .flex_none()
        .w(px(fit.width))
        .overflow_hidden()
        .child(Stack::new(("peek-action", at)).tip(fit.tip).child(button))
}

#[derive(IntoElement)]
struct Card {
    entry: HoverEntry,
    index: usize,
    width: f32,
    dual: bool,
    has_dots: bool,
    island: WeakEntity<Island>,
}

impl RenderOnce for Card {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let card = &self.entry;
        let title = card_title(card, theme.lang);
        let fit = fit::layout(card, &title, self.width, self.dual, &theme, window, cx);
        let body = self.body(title.clone(), &fit, &theme);
        let count = fit.actions.len();
        let buttons = fit.actions.into_iter().enumerate().map(|(at, action)| {
            action_button(
                &card.key,
                at,
                &card.buttons[at],
                action,
                self.island.clone(),
            )
        });
        div()
            .id(SharedString::from(format!("peek-cell-{}", card.key)))
            .role(Role::Group)
            .aria_label(title)
            .flex_none()
            .w(px(self.width))
            .h(unit(if self.has_dots { 38.0 } else { 42.0 }))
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
                        .when(!fit.stacked, |row| row.pr(unit(END)))
                        .children(buttons),
                )
            })
    }
}

impl Card {
    fn body(&self, title: SharedString, fit: &Layout, theme: &Theme) -> Stateful<Div> {
        let card = &self.entry;
        let key = card.key.clone();
        let label = card_label(card, theme.lang);
        let paint = if card.tone == Tone::Plain {
            Tone::Accent
        } else {
            card.tone
        };
        let head = div()
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap(unit(BADGE_GAP))
            .text_size(theme.text_size(Size::S))
            .line_height(theme.line_height(Size::S))
            .child(Text::plain("peek-title", title).bold(true).lines(1))
            .when(fit.badge, |head| {
                head.child(Badge::text(card.badge.clone()).paint(paint))
            });
        let words = Stack::new("peek-words")
            .grow(true)
            .gap(Size::None)
            .when(fit.clipped, |words| words.tip(label.clone()))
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
        let press_id = SharedString::from(format!("peek-card-{}-{}", card.key, self.index));
        let island = self.island.clone();
        div()
            .id(press_id)
            .role(Role::Button)
            .aria_label(label)
            .tab_index(0)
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
            .hover(move |style| style.bg(hover))
            .cursor_pointer()
            .when(fit.leading, |made| {
                made.children(leading(card, self.index, theme))
            })
            .child(words)
            .on_click(move |click, window, cx| {
                cx.stop_propagation();
                drop(island.update(cx, |island, cx| {
                    if !island.was_dragged(click) {
                        island.hover_card_pressed(&key, window, cx);
                    }
                }));
            })
    }
}

fn draw_dots(dots: &[Dot], theme: &Theme, cx: &mut Context<Island>) -> Stateful<Div> {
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
            .tab_index(0)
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
                island.select_peek(turn, window, cx);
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
        let dual = self.cards.len() > 1;
        let has_dots = self.dots.len() > 1;
        let gap = if dual { 8.0 } else { 0.0 };
        let width = ((self.width - 2.0 * SIDE - gap) / if dual { 2.0 } else { 1.0 }).max(0.0);
        let island = cx.entity().downgrade();
        let cards = self
            .cards
            .into_iter()
            .enumerate()
            .map(|(index, entry)| Card {
                entry,
                index,
                width,
                dual,
                has_dots,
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
            .pt(unit(if has_dots { 1.0 } else { 2.0 }))
            .pb(unit(if has_dots { 3.0 } else { 6.0 }))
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
                made.child(draw_dots(&self.dots, theme, cx))
            });
        div()
            .w(px(self.width))
            .h(px(self.height))
            .pt(px(self.top))
            .child(drawer)
            .into_any_element()
    }
}
