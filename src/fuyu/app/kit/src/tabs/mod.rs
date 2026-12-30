use std::{collections::HashMap, rc::Rc};

use gpui::{App, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px};

use crate::{reach::Reached, badge::{Badge, BadgeKind, count_text}, control::{Choose, Edged, Lettered, Opt, Outlined, Ring, by_keyboard, even_digits, plain_key, step_index}, popup::{notify_later, watch_bounds}, select::Select, theme::{lively, Radius, Size, Theme, Tone, unit}, words::Word};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tab {
    pub id: SharedString,
    pub label: SharedString,
    pub count: Option<u32>,
    pub dot: bool,
}

impl Tab {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self { id: id.into(), label: label.into(), ..Self::default() }
    }

    pub fn count(mut self, count: u32) -> Self {
        self.count = Some(count);
        self
    }

    pub fn dot(mut self, dot: bool) -> Self {
        self.dot = dot;
        self
    }
}

#[derive(IntoElement)]
pub struct Tabs {
    id: gpui::ElementId,
    name: SharedString,
    items: Vec<Tab>,
    active: SharedString,
    pills: bool,
    on_pick: Option<Choose<SharedString>>,
}

#[derive(Default)]
struct Measured {
    room: Pixels,
    widths: HashMap<(SharedString, Option<u32>, bool), Pixels>,
    scale: f32,
}

const GAP: f32 = 2.0;
const PILL_GAP: f32 = 4.0;

pub(crate) fn fitting(widths: &[f32], active: usize, room: f32, gap: f32, more: f32) -> Vec<bool> {
    let whole: f32 = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
    if whole <= room + 0.5 {
        return vec![true; widths.len()];
    }
    let mut left = room - more - widths.get(active).copied().unwrap_or(0.0);
    let mut open = true;
    widths
        .iter()
        .enumerate()
        .map(|(at, width)| {
            if at == active {
                return true;
            }
            open = open && left >= width + gap;
            if open {
                left -= width + gap;
            }
            open
        })
        .collect()
}

impl Tabs {
    pub fn new(id: impl Into<gpui::ElementId>, name: impl Into<SharedString>, items: impl IntoIterator<Item = Tab>, active: impl Into<SharedString>) -> Self {
        Self { id: id.into(), name: name.into(), items: items.into_iter().collect(), active: active.into(), pills: false, on_pick: None }
    }

    pub const fn pills(mut self) -> Self {
        self.pills = true;
        self
    }

    pub fn on_pick(mut self, pick: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(pick));
        self
    }
}

impl RenderOnce for Tabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let measured = window.use_keyed_state((self.id.clone(), "widths"), cx, |_, _| Measured::default());
        let handle = window.use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| cx.focus_handle()).read(cx).clone();
        let ringed = by_keyboard(&handle, window);
        let focused = handle.is_focused(window);
        let rem = f32::from(window.rem_size());
        let active = self.items.iter().position(|tab| tab.id == self.active);
        let key = |tab: &Tab| (tab.label.clone(), tab.count, tab.dot);
        let pills = self.pills;
        let gap = if pills { PILL_GAP } else { GAP };
        let shown = measured.update(cx, |measured, _| {
            let scale = rem * theme.font_scale;
            if measured.scale != scale {
                measured.widths.clear();
                measured.scale = scale;
            }
            let widths: Option<Vec<f32>> = self.items.iter().map(|tab| measured.widths.get(&key(tab)).map(|width| f32::from(*width))).collect();
            let room = (f32::from(measured.room) - if pills { 4.0 } else { 0.0 }).max(0.0);
            match widths {
                Some(widths) if room > 0.0 => fitting(&widths, active.unwrap_or(0), room, gap / 16.0 * rem, 32.0 / 16.0 * rem),
                _ => vec![true; self.items.len()],
            }
        });
        let count = self.items.len();
        let mut hidden = Vec::new();
        let mut unread = false;
        let mut tabs = Vec::new();
        for (at, tab) in self.items.iter().enumerate() {
            if !shown[at] {
                hidden.push(Opt { hint: tab.count.filter(|count| *count > 0).map_or_else(SharedString::default, |count| count.to_string().into()), ..Opt::new(tab.id.clone(), tab.label.clone()) });
                unread |= tab.dot;
                continue;
            }
            let on = Some(at) == active;
            let pick = self.on_pick.clone();
            let id = tab.id.clone();
            let kept = measured.clone();
            let mine = key(tab);
            let number = tab.count.filter(|count| *count > 0);
            let said: SharedString = match number {
                Some(number) => format!("{} {number}", tab.label).into(),
                None => tab.label.clone(),
            };
            tabs.push(
                div()
                    .id(("tab", at))
                    .role(Role::Tab)
                    .aria_label(said)
                    .aria_selected(on)
                    .aria_position_in_set(at + 1)
                    .aria_size_of_set(count)
                    .when(tab.dot, |made| made.aria_description(Word::Unread.shared(theme.lang)))
                    .when(focused && on, |made| made.aria_active_descendant())
                    .relative()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(unit(5.0))
                    .h(theme.control_height(Size::S))
                    .px(unit(10.0))
                    .rounded(theme.radius(if pills { Radius::Pill } else { Radius::Small }))
                    .when(pills, |made| made.sized(&theme, Size::S))
                    .ring_when(ringed && on, &theme)
                    .chosen(on, &theme)
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .map(|made| match (on, pills) {
                        (true, true) => made
                            .bg(theme.glass())
                            .when(!theme.contrast, |made| made.shadow(theme.glass_edge()))
                            .text_color(colors.text)
                            .font_weight(FontWeight::MEDIUM),
                        (true, false) => made.bg(colors.press).font_weight(FontWeight::MEDIUM),
                        (false, true) => made.text_color(colors.dim).hover(move |style| style.bg(colors.hover).text_color(colors.text).edged(colors.edge_over)),
                        (false, false) => made.text_color(colors.dim).hover(move |style| style.bg(colors.hover).edged(colors.edge_over)),
                    })
                    .child(watch_bounds(move |bounds, cx| {
                        kept.update(cx, |kept, cx| {
                            if kept.widths.insert(mine, bounds.size.width) != Some(bounds.size.width) {
                                notify_later(cx);
                            }
                        });
                    }))
                    .child(tab.label.clone())
                    .children(number.map(|number| {
                        if pills {
                            div()
                                .sized(&theme, Size::Xs)
                                .font_features(even_digits())
                                .text_color(if on { colors.dim } else { colors.faint })
                                .child(count_text(number))
                                .into_any_element()
                        } else {
                            Badge::new(BadgeKind::Count(number)).paint(if on { Tone::Accent } else { Tone::Plain }).into_any_element()
                        }
                    }))
                    .when(tab.dot, |made| made.child(Badge::new(BadgeKind::Dot).paint(Tone::Danger)))
                    .on_activate(move |_, window, cx| {
                        cx.stop_propagation();
                        if let (false, Some(pick)) = (on, &pick) {
                            pick(id.clone(), window, cx);
                        }
                    }),
            );
        }
        let more = (!hidden.is_empty()).then(|| {
            let pick = self.on_pick.clone();
            div()
                .relative()
                .flex_none()
                .child(Select::new("more", Word::Others.shared(theme.lang), hidden).small("ellipsis").on_pick(move |id, window, cx| {
                    if let Some(pick) = &pick {
                        pick(id, window, cx);
                    }
                }))
                .when(unread, |made| made.child(div().absolute().top(unit(2.0)).right(unit(2.0)).child(Badge::new(BadgeKind::Dot).paint(Tone::Danger))))
        });
        let ids: Vec<_> = self.items.iter().map(|tab| tab.id.clone()).collect();
        let pick = self.on_pick;
        let strip = div()
            .id("strip")
            .role(Role::TabList)
            .aria_label(self.name)
            .flex()
            .items_center()
            .gap(unit(gap))
            .children(tabs)
            .track_focus(&handle.clone().tab_stop(lively(cx)))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if handle.is_focused(window)
                    && let Some(key) = plain_key(event).filter(|key| !matches!(*key, "up" | "down"))
                    && let Some(next) = step_index(key, active.unwrap_or(0), ids.len())
                {
                    cx.stop_propagation();
                    if let (true, Some(pick)) = (Some(next) != active, &pick) {
                        pick(ids[next].clone(), window, cx);
                    }
                }
            });
        div()
            .id(self.id)
            .relative()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .when(pills, |made| made.p(px(2.0)))
            .flex()
            .items_center()
            .gap(unit(gap))
            .child(watch_bounds(move |bounds, cx| {
                measured.update(cx, |measured, cx| {
                    if measured.room != bounds.size.width {
                        measured.room = bounds.size.width;
                        notify_later(cx);
                    }
                });
            }))
            .child(strip)
            .children(more)
    }
}

#[cfg(test)]
mod tests;
