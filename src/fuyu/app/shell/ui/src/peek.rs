use std::time::Duration;

use app_kit::{
    Lang, Radius, Size, Theme, Tone,
    badge::Badge,
    button::Button,
    icon::Icon,
    image::{Fit, Image, Source},
    unit,
};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
    transparent_black,
};

use crate::{
    host::{HoverButton, HoverCover, HoverEntry},
    island::Island,
    letters::lettered,
    words::{Word, named},
};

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
    fallback_name: &SharedString,
    at: usize,
    spec: &HoverButton,
    cx: &mut Context<Island>,
) -> Button {
    let island = cx.entity().downgrade();
    let key = card_key.clone();
    let action = spec.action.clone();
    let id = SharedString::from(format!("peek-btn-{at}-{}:{key}{action}", key.len()));
    let spoken = if !spec.name.is_empty() {
        spec.name.clone()
    } else if !spec.label.is_empty() {
        spec.label.clone()
    } else {
        fallback_name.clone()
    };
    let made = match (&spec.icon, spec.label.is_empty()) {
        (Some(icon), true) => Button::icon_only(id, icon.clone(), spoken),
        _ => Button::new(
            id,
            if spec.label.is_empty() {
                spoken.clone()
            } else {
                spec.label.clone()
            },
        )
        .name(spoken)
        .when_some(spec.icon.clone(), Button::icon),
    };
    made.style(spec.style)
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
        })
}

fn draw_card(
    card: &HoverEntry,
    index: usize,
    dual: bool,
    has_dots: bool,
    theme: &Theme,
    cx: &mut Context<Island>,
) -> Div {
    let key = card.key.clone();
    let fallback = card_title(card, theme.lang);
    let label = card_label(card, theme.lang);
    let paint = if card.tone == Tone::Plain {
        Tone::Accent
    } else {
        card.tone
    };
    let limit = if dual { 1 } else { 2 };
    let buttons: Vec<Button> = card
        .buttons
        .iter()
        .take(limit)
        .enumerate()
        .map(|(at, spec)| action_button(&key, &fallback, at, spec, cx))
        .collect();
    let badge = (!card.badge.is_empty()).then(|| Badge::text(card.badge.clone()).paint(paint));
    let head = div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(unit(6.0))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(theme.text_size(Size::S))
                .line_height(theme.line_height(Size::S))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.colors.text)
                .child(fallback),
        )
        .children(badge);
    let body = (!card.body.is_empty()).then(|| {
        div()
            .w_full()
            .min_w_0()
            .truncate()
            .text_size(theme.text_size(Size::Xs))
            .line_height(theme.line_height(Size::Xs))
            .text_color(theme.colors.dim)
            .child(card.body.clone())
    });
    let (hover, focus) = (theme.colors.hover, theme.colors.focus);
    let row_height = if has_dots { 38.0 } else { 42.0 };
    let press_id = SharedString::from(format!("peek-card-{}-{index}", card.key));
    let body_button = div()
        .id(press_id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .flex_1()
        .min_w_0()
        .h_full()
        .px(unit(6.0))
        .flex()
        .items_center()
        .gap(unit(8.0))
        .rounded(theme.radius(Radius::Medium))
        .border_1()
        .border_color(transparent_black())
        .focus_visible(move |style| style.border_color(focus))
        .hover(move |style| style.bg(hover))
        .cursor_pointer()
        .children(leading(card, index, theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .justify_center()
                .child(head)
                .children(body),
        )
        .on_click(cx.listener(move |island, click, window, cx| {
            cx.stop_propagation();
            if !island.was_dragged(click) {
                island.hover_card_pressed(&key, window, cx);
            }
        }));
    div()
        .flex_1()
        .min_w_0()
        .h(unit(row_height))
        .flex()
        .items_center()
        .gap(unit(4.0))
        .child(body_button)
        .when(!buttons.is_empty(), |made| {
            made.child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(unit(4.0))
                    .pr(unit(2.0))
                    .children(buttons),
            )
        })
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
        let cards = self
            .cards
            .iter()
            .enumerate()
            .map(|(index, card)| draw_card(card, index, dual, has_dots, theme, cx));
        let row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(unit(if dual { 8.0 } else { 0.0 }))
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
