use app_kit::{
    Keys, Size, Theme,
    badge::{Badge, BadgeKind},
    button::Button,
    measuring,
};
use gpui::{
    App, AvailableSpace, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window,
    prelude::FluentBuilder, size,
};

use super::{COVER, HoverButton, ICON_BOX, card_title, lettered, named};

pub(super) const GAP: f32 = 4.0;
pub(super) const BADGE_GAP: f32 = 6.0;
pub(super) const END: f32 = 2.0;
const MAX_ACTION: f32 = 160.0;

pub(super) struct Action {
    pub name: SharedString,
    pub confirm_name: Option<SharedString>,
    pub shortcut: Option<SharedString>,
    pub label: SharedString,
    pub width: f32,
    pub scale: f32,
    pub bare: bool,
    pub icon: bool,
    pub tip: SharedString,
}

pub(super) struct Layout {
    pub caption: SharedString,
    pub height: f32,
    pub padding: f32,
    pub gap: f32,
    pub leading: bool,
    pub inline_icon: bool,
    pub stacked: bool,
    pub badge: bool,
    pub clipped: bool,
    pub actions: Vec<Action>,
}

struct Measure<'a> {
    theme: &'a Theme,
    window: &'a mut Window,
    cx: &'a mut App,
}

impl Measure<'_> {
    fn width(&mut self, item: impl IntoElement) -> f32 {
        let room = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let mut item = lettered(self.theme).flex().child(item).into_any_element();
        f32::from(item.layout_as_root(room, self.window, self.cx).width).ceil()
    }

    fn text(&mut self, value: &SharedString, size: Size, weight: FontWeight) -> f32 {
        if value.is_empty() {
            return 0.0;
        }
        self.width(
            gpui::div()
                .whitespace_nowrap()
                .text_size(self.theme.text_size(size))
                .font_weight(weight)
                .child(value.clone()),
        )
    }

    fn action(&mut self, spec: &HoverButton, cell: &super::Card, at: usize) -> Action {
        let card = &cell.entry;
        let lang = self.theme.lang;
        let name = [&spec.name, &spec.label]
            .into_iter()
            .find(|value| !value.is_empty())
            .cloned()
            .unwrap_or_else(|| card_title(card, lang));
        let label = if spec.label.is_empty() {
            name.clone()
        } else {
            spec.label.clone()
        };
        let name = if (cell.same_title || spec.confirm.is_some()) && name != card.plugin {
            named(&card.plugin, &name, lang)
        } else {
            name
        };
        let bare = spec.icon.is_some() && spec.label.is_empty();
        let shortcut = cell.targets.as_ref().and_then(|_| {
            let key = Keys::in_window(&spec.shortcut).keystroke()?;
            (key.key != "escape" || key.modifiers.modified()).then(|| spec.shortcut.clone())
        });
        let mut measure = |value: &SharedString, asking: bool| {
            let id = ("peek-measure", at * 2 + usize::from(asking));
            let sample = Button::new(id, value.clone())
                .style(spec.style)
                .size(Size::Xs)
                .disabled(true)
                .when_some(shortcut.clone(), Button::shortcut)
                .when(spec.icon.is_some() || spec.busy, |button| {
                    button.icon("circle")
                });
            self.width(sample) + 1.0
        };
        let mut width = if bare { 0.0 } else { measure(&label, false) };
        let confirm_name = spec.confirm.as_ref().map(|confirm| {
            let value = if confirm.is_empty() {
                app_kit::Word::Confirm.shared(lang)
            } else {
                confirm.clone()
            };
            width = width.max(measure(&value, true));
            named(&card.plugin, &value, lang)
        });
        Action {
            name,
            confirm_name,
            shortcut,
            label,
            width,
            scale: 1.0,
            bare,
            icon: spec.icon.is_some(),
            tip: SharedString::default(),
        }
    }
}

impl Action {
    fn fit(&mut self, spec: &HoverButton, limit: f32, square: f32) {
        let clipped = self.width > limit;
        if clipped && self.icon && spec.confirm.is_none() {
            self.bare = true;
            self.width = square;
        } else if clipped && !self.bare {
            self.icon = false;
        }
        self.width = self.width.max(square).min(limit);
        if clipped || self.name != self.label || self.bare && self.shortcut.is_some() {
            let mut tip = self.name.to_string();
            if let Some(shortcut) = &self.shortcut {
                tip.push_str(&format!(" ({})", Keys::in_window(shortcut).shown()));
            }
            if let Some(confirm) = &spec.confirm && !confirm.is_empty() {
                tip.push('\n');
                tip.push_str(confirm);
            }
            self.tip = tip.into();
        }
    }
}

pub(super) fn layout(
    cell: &super::Card,
    title: &SharedString,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Layout {
    let card = &cell.entry;
    let (width, dual, has_dots) = (cell.width, cell.dual, cell.has_dots);
    let count = super::button_count(card, dual);
    let buttons = &card.buttons[..count];
    let square = f32::from(theme.control_height(Size::Xs).to_pixels(window.rem_size())).ceil();
    let mut actions: Vec<_> = measuring(window, cx, |window, cx| {
        let mut measure = Measure { theme, window, cx };
        buttons
            .iter()
            .enumerate()
            .map(|(at, spec)| measure.action(spec, cell, at))
            .collect()
    });
    let mut measure = Measure { theme, window, cx };
    let head = measure.text(title, Size::S, FontWeight::SEMIBOLD);
    let body = measure.text(&card.body, Size::Xs, FontWeight::NORMAL);
    let height = if has_dots { 38.0 } else { 42.0 };
    let available = if has_dots { height } else { 50.0 };
    let line = f32::from(
        theme
            .line_height(Size::Xs)
            .to_pixels(measure.window.rem_size()),
    );
    let keys: Vec<_> = buttons
        .iter()
        .zip(&actions)
        .map(|(spec, action)| {
            let Some(shortcut) = &action.shortcut else {
                return 0.0;
            };
            if spec.icon.is_some() && spec.confirm.is_none() {
                return 0.0;
            }
            let caps = measure.width(Badge::new(BadgeKind::Key(shortcut.clone())));
            caps + 21.0 + line * 2.5
        })
        .collect();
    let keyed = keys.iter().any(|width| *width > 0.0);
    let key_space = keys
        .iter()
        .zip(&actions)
        .map(|(&least, action)| least.min(action.width).max(square))
        .sum::<f32>();
    let stack_height = (line + square + 2.0).ceil();
    let long_prompt = cell.same_title
        && buttons
            .iter()
            .zip(&actions)
            .any(|(button, action)| button.confirm.is_some() && action.width > width * 0.54);
    let stacked = count > 0
        && stack_height <= available
        && (width < 68.0 + count as f32 * 38.0 || keyed && key_space > width * 0.54 || long_prompt);
    let height = if stacked {
        height.max(stack_height)
    } else {
        height
    };
    let compact = dual || width < 300.0;
    let padding = if compact { 2.0 } else { 6.0 };
    let gap = if compact { 5.0 } else { 8.0 };
    let inline_icon = card.cover.is_none()
        && card.icon.is_some()
        && !card.body.is_empty()
        && !stacked
        && (head > width || keyed);
    let leading = !inline_icon
        && !stacked
        && (!keyed || key_space + 100.0 <= width)
        && (card.cover.is_some() || card.icon.is_some())
        && width >= 120.0 + count as f32 * 56.0;
    let picture = if card.cover.is_some() {
        COVER
    } else {
        ICON_BOX
    };
    let frame = 2.0 * (padding + 1.0);
    let inset = frame + if leading { picture + gap } else { 0.0 };
    let space = (width - inset - END - GAP * count as f32).max(0.0);
    let body = if inline_icon {
        body + f32::from(
            theme
                .icon_size(Size::S)
                .to_pixels(measure.window.rem_size()),
        ) + GAP
    } else {
        body
    };
    let budget = if stacked {
        (width - GAP * count.saturating_sub(1) as f32).max(0.0)
    } else if keyed {
        (width * 0.54).max(key_space).min((space - 38.0).max(0.0))
    } else {
        let reserved = head.max(body).clamp(space * 0.51, space * 0.59);
        space - reserved
    };
    let share = budget / count.max(1) as f32;
    let spare: f32 = actions
        .iter()
        .map(|action| (share - action.width.max(square)).max(0.0))
        .sum();
    let limit = (share + spare).floor();
    for ((action, spec), least) in actions.iter_mut().zip(buttons).zip(keys) {
        let needed = if spec.confirm.is_some() && least > 0.0 {
            action.width
        } else {
            least.min(action.width)
        };
        let cap = if stacked {
            limit
        } else {
            limit.min(MAX_ACTION.max(needed))
        };
        action.fit(spec, cap, square);
        if action.width < needed {
            action.scale = (action.width / needed).max(0.8);
        }
    }
    let text = if stacked || count == 0 {
        width - inset
    } else {
        space - actions.iter().map(|action| action.width).sum::<f32>()
    };
    let badge = !stacked
        && !card.badge.is_empty()
        && head + BADGE_GAP < text
        && head + BADGE_GAP + measure.width(Badge::text(card.badge.clone())) + 1.0 <= text;
    let clipped = head > text
        || body > text
        || stacked && !card.body.is_empty()
        || !badge && !card.badge.is_empty();
    let caption = if cell.same_title
        && stacked
        && let Some((button, action)) = buttons.first().zip(actions.first())
        && !button.name.is_empty()
        && button.name != button.label
    {
        let both = format!("{} · {}", action.name, card.title).into();
        if !card.title.is_empty() && measure.text(&both, Size::Xs, FontWeight::SEMIBOLD) <= text {
            both
        } else {
            action.name.clone()
        }
    } else {
        title.clone()
    };
    Layout {
        caption,
        height,
        padding,
        gap,
        leading,
        inline_icon,
        stacked,
        badge,
        clipped,
        actions,
    }
}
