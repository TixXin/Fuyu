use app_kit::{Size, Theme, badge::Badge, button::Button, measuring};
use gpui::{
    App, AvailableSpace, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window,
    prelude::FluentBuilder, size,
};

use super::{COVER, HoverButton, HoverEntry, ICON_BOX, lettered};

pub(super) const GAP: f32 = 4.0;
pub(super) const BADGE_GAP: f32 = 6.0;
pub(super) const END: f32 = 2.0;
const MAX_ACTION: f32 = 160.0;

pub(super) struct Action {
    pub name: SharedString,
    pub label: SharedString,
    pub width: f32,
    pub bare: bool,
    pub icon: bool,
    pub tip: SharedString,
}

pub(super) struct Layout {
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

    fn action(&mut self, spec: &HoverButton, fallback: &SharedString, at: usize) -> Action {
        let name = [&spec.name, &spec.label]
            .into_iter()
            .find(|value| !value.is_empty())
            .unwrap_or(fallback)
            .clone();
        let label = if spec.label.is_empty() {
            name.clone()
        } else {
            spec.label.clone()
        };
        let bare = spec.icon.is_some() && spec.label.is_empty();
        let lang = self.theme.lang;
        let mut measure = |value: &SharedString, asking: bool| {
            let id = ("peek-measure", at * 2 + usize::from(asking));
            let sample = Button::new(id, value.clone())
                .style(spec.style)
                .size(Size::Xs)
                .disabled(true)
                .shortcut(spec.shortcut.clone())
                .when(spec.icon.is_some() || spec.busy, |button| {
                    button.icon("circle")
                });
            self.width(sample) + 1.0
        };
        let mut width = if bare { 0.0 } else { measure(&label, false) };
        if let Some(confirm) = &spec.confirm {
            let value = if confirm.is_empty() {
                app_kit::Word::Confirm.shared(lang)
            } else {
                confirm.clone()
            };
            width = width.max(measure(&value, true));
        }
        Action {
            name,
            label,
            width,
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
        if clipped || self.bare && !spec.shortcut.is_empty() {
            let mut tip = self.label.to_string();
            if !spec.shortcut.is_empty() {
                tip.push_str(&format!(
                    " ({})",
                    app_kit::Keys::in_window(&spec.shortcut).shown()
                ));
            }
            if let Some(confirm) = &spec.confirm {
                tip.push('\n');
                tip.push_str(confirm);
            }
            self.tip = tip.into();
        }
    }
}

pub(super) fn layout(
    card: &HoverEntry,
    title: &SharedString,
    width: f32,
    dual: bool,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Layout {
    let count = card.buttons.len().min(if dual { 1 } else { 2 });
    let buttons = &card.buttons[..count];
    let square = f32::from(theme.control_height(Size::Xs).to_pixels(window.rem_size())).ceil();
    let mut actions: Vec<_> = measuring(window, cx, |window, cx| {
        let mut measure = Measure { theme, window, cx };
        buttons
            .iter()
            .enumerate()
            .map(|(at, spec)| measure.action(spec, title, at))
            .collect()
    });
    let mut measure = Measure { theme, window, cx };
    let head = measure.text(title, Size::S, FontWeight::SEMIBOLD);
    let body = measure.text(&card.body, Size::Xs, FontWeight::NORMAL);
    let stacked = count > 0 && width < 68.0 + count as f32 * 38.0;
    let compact = dual || width < 300.0;
    let padding = if compact { 2.0 } else { 6.0 };
    let gap = if compact { 5.0 } else { 8.0 };
    let keys = buttons
        .iter()
        .any(|b| b.icon.is_none() && !b.shortcut.is_empty());
    let inline_icon = card.cover.is_none()
        && card.icon.is_some()
        && !card.body.is_empty()
        && !stacked
        && (head > width || keys);
    let leading = !inline_icon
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
    } else if keys {
        (width * 0.54).min(space)
    } else {
        let reserved = head.max(body).clamp(space * 0.51, space * 0.59);
        space - reserved
    };
    let share = budget / count.max(1) as f32;
    let spare: f32 = actions
        .iter()
        .map(|action| (share - action.width.max(square)).max(0.0))
        .sum();
    let limit = (share + spare).floor().min(MAX_ACTION);
    for (action, spec) in actions.iter_mut().zip(buttons) {
        action.fit(spec, limit, square);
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
    Layout {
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
