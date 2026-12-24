use app_kit::{
    Size, Theme, Tone,
    badge::{Badge, BadgeKind},
    icon::Icon,
    progress::{Progress, ProgressStyle},
    time_text::TimeText,
    unit,
};
use app_shell_core::{
    bar::{
        items::{Offered, Zone},
        lanes::Side,
        plan::{Measured, Plan, PlanRules, plan},
        room::{BarRoom, WidthMode},
    },
    settings::IslandSettings,
};
use gpui::{
    AnyElement, App, AvailableSpace, Context, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px, size,
};

use crate::{host::TrailEntry, island::Island, letters::lettered, words::hidden_items};

pub const PADDING: f64 = 14.0;
pub const GAP: f64 = 10.0;
pub const CHIP: f64 = 30.0;
const ITEM_HEIGHT: f32 = 26.0;

fn draw(entry: &TrailEntry, theme: &Theme) -> gpui::Div {
    let id = |part: &'static str| SharedString::from(format!("{}-{part}", entry.key));
    let tone = entry.tone;
    lettered(theme)
        .flex()
        .flex_none()
        .items_center()
        .gap(unit(5.0))
        .h(unit(ITEM_HEIGHT))
        .whitespace_nowrap()
        .text_size(theme.text_size(Size::S))
        .line_height(theme.line_height(Size::S))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.tone(tone))
        .children(
            entry
                .icon
                .clone()
                .map(|icon| Icon::new(icon).size(Size::S).paint(tone)),
        )
        .children(entry.progress.clone().map(|amount| {
            let paint = if tone == Tone::Plain {
                Tone::Accent
            } else {
                tone
            };
            Progress::new(id("progress"), entry.name.clone(), amount)
                .style(ProgressStyle::Ring)
                .size(Size::Xs)
                .paint(paint)
        }))
        .children(
            entry
                .time
                .clone()
                .map(|clock| TimeText::new(id("time"), clock).size(Size::S).paint(tone)),
        )
        .when(!entry.text.is_empty(), |made| {
            made.child(
                div()
                    .max_w(unit(200.0))
                    .truncate()
                    .child(entry.text.clone()),
            )
        })
}

pub fn measured_plan(
    trail: &[TrailEntry],
    settings: &IslandSettings,
    screen_width: f64,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Plan {
    let items: Vec<Measured> = trail
        .iter()
        .map(|entry| {
            let zone = match entry.side {
                Side::Left => Zone::Left,
                Side::Right => Zone::Right,
            };
            let room = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
            let drawn = draw(entry, theme)
                .into_any_element()
                .layout_as_root(room, window, cx);
            Measured {
                offered: Offered::new(&entry.key, zone, entry.rank),
                width: f64::from(f32::from(drawn.width)),
            }
        })
        .collect();
    let room = BarRoom {
        width_extra: settings.bar_width_extra,
        screen_width,
        ..BarRoom::default()
    };
    let cap = room.cap(settings.bar_mode);
    let fixed = match settings.bar_mode {
        WidthMode::Auto => None,
        WidthMode::Fixed => Some(settings.bar_fixed_width.min(cap)),
        WidthMode::Strip => Some((cap * settings.bar_strip_percent / 100.0).round()),
    };
    let rules = PlanRules {
        padding: PADDING,
        gap: GAP,
        chip: CHIP,
        cap,
        fixed,
        width_extra: settings.bar_width_extra,
        shows_more: settings.shows_more,
    };
    plan(&items, &settings.bar_items, rules)
}

pub fn bar(
    trail: &[TrailEntry],
    plan: &Plan,
    height: f64,
    theme: &Theme,
    cx: &mut Context<Island>,
) -> AnyElement {
    let item = |index: &usize, cx: &mut Context<Island>| {
        let entry = &trail[*index];
        let key = entry.key.clone();
        draw(entry, theme)
            .id(entry.key.clone())
            .role(Role::Button)
            .aria_label(entry.name.clone())
            .cursor_pointer()
            .on_click(cx.listener(move |island, _, window, cx| {
                cx.stop_propagation();
                island.trail_pressed(&key, window, cx);
            }))
    };
    let side = |zone: &[usize], cx: &mut Context<Island>| {
        let items: Vec<_> = zone.iter().map(|index| item(index, cx)).collect();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(GAP as f32))
            .children(items)
    };
    let more = (!plan.more.is_empty()).then(|| {
        div()
            .id("more")
            .role(Role::Label)
            .aria_label(hidden_items(plan.more.len(), theme.lang))
            .w(px(CHIP as f32))
            .h(unit(20.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(theme.colors.hover)
            .text_size(theme.text_size(Size::Xs))
            .text_color(theme.colors.dim)
            .child(format!("+{}", plan.more.len()))
    });
    let (left, center) = (side(&plan.left, cx), side(&plan.center, cx));
    let right = side(&plan.right, cx).children(more);
    lettered(theme)
        .w(px(plan.width as f32))
        .h(px(height as f32))
        .px(px(PADDING as f32))
        .flex()
        .items_center()
        .justify_between()
        .when(plan.is_empty(), |made| {
            made.justify_center()
                .child(Badge::new(BadgeKind::Dot).paint(Tone::Dim))
        })
        .when(!plan.is_empty(), |made| {
            made.child(left)
                .when(!plan.center.is_empty(), |made| made.child(center))
                .child(right)
        })
        .into_any_element()
}
