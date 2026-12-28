use std::rc::Rc;

use gpui::{App, Context, ElementId, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, transparent_black};

use crate::{control::{Choose, Lettered, Tip, by_keyboard, plain_key, step_index}, icon::Icon, popup::{notify_later, watch_bounds}, theme::{Size, Theme, Tone, lively, unit}, tween::Tween};

const AROUND: f32 = 3.0;

#[derive(Clone, Debug)]
struct Part {
    id: SharedString,
    label: SharedString,
    icon: &'static str,
}

#[derive(IntoElement)]
pub struct TabPill {
    id: ElementId,
    name: SharedString,
    parts: Vec<Part>,
    picked: SharedString,
    icons: bool,
    words: bool,
    small: bool,
    bare: bool,
    on_pick: Option<Choose<SharedString>>,
}

#[derive(Default)]
struct Measured {
    widths: Vec<Pixels>,
    thumb: Option<[Tween; 2]>,
}

impl Measured {
    fn saw(&mut self, at: usize, width: Pixels, cx: &mut Context<Self>) {
        if self.widths.len() <= at {
            self.widths.resize(at + 1, px(0.0));
        }
        if self.widths[at] != width {
            self.widths[at] = width;
            self.thumb = None;
            notify_later(cx);
        }
    }

    fn thumb(&mut self, at: usize, count: usize, window: &Window, cx: &App) -> Option<[f32; 2]> {
        let widths = self.widths.get(..count)?;
        if widths.contains(&px(0.0)) {
            return None;
        }
        let place = [widths[..at].iter().map(|width| f32::from(*width)).sum(), f32::from(widths[at])];
        let thumb = self.thumb.get_or_insert_with(|| place.map(Tween::new));
        for (tween, to) in thumb.iter_mut().zip(place) {
            tween.aim(to, cx);
        }
        Some([thumb[0].now(window, cx), thumb[1].now(window, cx)])
    }
}

impl TabPill {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self { id: id.into(), name: name.into(), parts: Vec::new(), picked: SharedString::default(), icons: true, words: true, small: false, bare: false, on_pick: None }
    }

    pub fn tab(mut self, id: impl Into<SharedString>, label: impl Into<SharedString>, icon: &'static str) -> Self {
        self.parts.push(Part { id: id.into(), label: label.into(), icon });
        self
    }

    pub fn picked(mut self, id: impl Into<SharedString>) -> Self {
        self.picked = id.into();
        self
    }

    pub const fn icons(mut self, icons: bool) -> Self {
        self.icons = icons;
        self
    }

    pub const fn words(mut self, words: bool) -> Self {
        self.words = words;
        self
    }

    pub const fn small(mut self) -> Self {
        self.small = true;
        self
    }

    pub const fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    pub fn on_pick(mut self, pick: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(pick));
        self
    }
}

impl RenderOnce for TabPill {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, name, parts, picked, icons, words, small, bare, on_pick } = self;
        let size = if small { Size::S } else { Size::M };
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let count = parts.len();
        let at = parts.iter().position(|part| part.id == picked).unwrap_or(0);
        let measured = window.use_keyed_state((id.clone(), "widths"), cx, |_, _| Measured::default());
        let handle = window.use_keyed_state((id.clone(), "focus"), cx, |_, cx| cx.focus_handle()).read(cx).clone();
        let ringed = by_keyboard(&handle, window);
        let around = unit(AROUND).to_pixels(window.rem_size());
        let thumb = measured.update(cx, |measured, cx| measured.thumb(at, count, window, cx)).map(|[left, wide]| {
            div()
                .absolute()
                .top(around)
                .bottom(around)
                .left(around + px(left))
                .w(px(wide))
                .rounded_full()
                .bg(theme.glass())
                .shadow(theme.glass_edge())
                .border(px(1.5))
                .border_color(if ringed { colors.focus } else { transparent_black() })
        });
        let ids: Vec<_> = parts.iter().map(|part| part.id.clone()).collect();
        let by_key = on_pick.clone();
        let held = handle.clone();
        div()
            .id(id)
            .role(Role::TabList)
            .aria_label(name)
            .track_focus(&handle.tab_index(0).tab_stop(lively(cx)))
            .relative()
            .flex_none()
            .p(around)
            .rounded_full()
            .when(!bare, |made| made.bg(theme.glass_bed()))
            .flex()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if held.is_focused(window)
                    && let Some(key) = plain_key(event).filter(|key| !matches!(*key, "up" | "down"))
                    && let Some(next) = step_index(key, at, ids.len())
                {
                    cx.stop_propagation();
                    if let (true, Some(pick)) = (next != at, &by_key) {
                        pick(ids[next].clone(), window, cx);
                    }
                }
            })
            .children(thumb)
            .children(parts.into_iter().enumerate().map(|(index, part)| {
                let (on, pick, id, seen) = (index == at, on_pick.clone(), part.id.clone(), measured.clone());
                div()
                    .id(part.id)
                    .role(Role::Tab)
                    .aria_label(part.label.clone())
                    .aria_selected(on)
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(count)
                    .relative()
                    .flex_none()
                    .h(theme.control_height(size))
                    .px(unit(if icons { 13.0 } else { 11.0 }))
                    .flex()
                    .items_center()
                    .gap(unit(6.0))
                    .rounded_full()
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .sized(&theme, size)
                    .when(!on, |made| made.text_color(colors.dim).hover(move |style| style.text_color(colors.text)))
                    .child(watch_bounds(move |bounds, cx| seen.update(cx, |seen, cx| seen.saw(index, bounds.size.width, cx))))
                    .children((icons || !words).then(|| Icon::new(part.icon).size(Size::S).paint(if on { Tone::Plain } else { Tone::Dim })))
                    .children(words.then(|| part.label.clone()))
                    .when(!words, |made| made.tip(part.label, &theme))
                    .when_some(pick.filter(|_| !on), |made, pick| made.on_click(move |_, window, cx| pick(id.clone(), window, cx)))
            }))
    }
}

#[cfg(test)]
mod tests;
