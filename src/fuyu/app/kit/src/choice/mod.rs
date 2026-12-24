use std::rc::Rc;

use gpui::{App, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Toggled, Window, div, prelude::FluentBuilder, transparent_black};

use crate::{control::{Choose, FADED, Lettered, Opt, Ring, by_keyboard, plain_key, step_index}, icon::Icon, theme::{Radius, Size, Theme, Tone, unit}};

type Picks = Vec<SharedString>;

#[derive(IntoElement)]
pub struct Choice {
    id: gpui::ElementId,
    name: SharedString,
    options: Vec<Opt>,
    picked: Picks,
    multiple: bool,
    cards: bool,
    disabled: bool,
    on_pick: Option<Choose<Picks>>,
}

pub(crate) fn after_pick(options: &[Opt], picked: &[SharedString], at: usize, multiple: bool) -> Option<Picks> {
    let id = &options.get(at)?.id;
    let there = picked.contains(id);
    if !multiple {
        return (!there).then(|| vec![id.clone()]);
    }
    Some(options.iter().map(|opt| &opt.id).filter(|other| if *other == id { !there } else { picked.contains(other) }).cloned().collect())
}

fn digit(key: &str, count: usize) -> Option<usize> {
    let at = key.parse::<usize>().ok().filter(|digit| (1..=9).contains(digit))? - 1;
    (at < count).then_some(at)
}

impl Choice {
    pub fn new(id: impl Into<gpui::ElementId>, name: impl Into<SharedString>, options: impl IntoIterator<Item = Opt>) -> Self {
        Self { id: id.into(), name: name.into(), options: options.into_iter().collect(), picked: Vec::new(), multiple: false, cards: false, disabled: false, on_pick: None }
    }

    pub fn picked(mut self, picked: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.picked = picked.into_iter().map(Into::into).collect();
        self
    }

    pub fn multiple(mut self, multiple: bool) -> Self {
        self.multiple = multiple;
        self
    }

    pub fn cards(mut self, cards: bool) -> Self {
        self.cards = cards;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_pick(mut self, pick: impl Fn(Picks, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(pick));
        self
    }

    fn mark(&self, on: bool, theme: &Theme) -> gpui::Div {
        let colors = theme.colors;
        div()
            .flex_none()
            .size(unit(16.0))
            .mt(unit(1.0))
            .flex()
            .items_center()
            .justify_center()
            .map(|mark| if self.multiple { mark.rounded(unit(4.0)) } else { mark.rounded_full() })
            .border(unit(1.5))
            .border_color(if on { colors.accent } else { colors.faint })
            .when(on, |mark| mark.bg(colors.accent).text_color(colors.on_accent))
            .when(on && self.multiple, |mark| mark.child(Icon::new("check").size(Size::Xs)))
            .when(on && !self.multiple, |mark| mark.child(div().size(unit(6.0)).rounded_full().bg(colors.on_accent)))
    }
}

impl RenderOnce for Choice {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let count = self.options.len();
        let state = window.use_keyed_state((self.id.clone(), "at"), cx, |_, cx| (cx.focus_handle(), None::<usize>));
        let (handle, at) = state.read(cx).clone();
        let first = self.options.iter().position(|opt| self.picked.contains(&opt.id));
        let at = at.filter(|_| self.multiple).or(first).unwrap_or(0).min(count.saturating_sub(1));
        let ringed = by_keyboard(&handle, window);
        let off = self.disabled;

        let choose: Choose<usize> = {
            let (options, picked, multiple, on_pick, state) = (self.options.clone(), self.picked.clone(), self.multiple, self.on_pick.clone(), state.clone());
            Rc::new(move |at, window, cx| {
                state.update(cx, |state, cx| {
                    state.1 = Some(at);
                    cx.notify();
                });
                if let (Some(picks), Some(on_pick)) = (after_pick(&options, &picked, at, multiple), &on_pick) {
                    on_pick(picks, window, cx);
                }
            })
        };

        let items = self.options.iter().enumerate().map(|(index, opt)| {
            let on = self.picked.contains(&opt.id);
            let choose = Rc::clone(&choose);
            let item = div()
                .id(("choice", index))
                .role(if self.multiple { Role::CheckBox } else { Role::RadioButton })
                .aria_label(opt.label.clone())
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .aria_position_in_set(index + 1)
                .aria_size_of_set(count)
                .when(!opt.hint.is_empty(), |made| made.aria_description(opt.hint.clone()))
                .when(index == at, |made| made.aria_active_descendant())
                .ring_when(ringed && index == at, &theme)
                .min_w_0()
                .max_w_full()
                .flex()
                .when(!off, |made| {
                    let over = if on { theme.colors.accent.opacity(0.24) } else { colors.press };
                    made.cursor_pointer().hover(move |style| style.bg(over)).on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        choose(index, window, cx);
                    })
                });
            if self.cards {
                item.w_full()
                    .gap(theme.space(Size::M))
                    .p(theme.space(Size::M))
                    .rounded(theme.radius(Radius::Medium))
                    .bg(if on { theme.wash(Tone::Accent) } else { colors.card })
                    .child(self.mark(on, &theme))
                    .children(opt.icon.clone().map(|icon| Icon::new(icon).size(Size::L)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().child(opt.label.clone()))
                            .when(!opt.hint.is_empty(), |made| made.child(div().sized(&theme, Size::S).text_color(colors.dim).child(opt.hint.clone()))),
                    )
            } else {
                item.items_center()
                    .gap(unit(5.0))
                    .h(theme.control_height(Size::M))
                    .px(unit(10.0))
                    .rounded(theme.radius(Radius::Pill))
                    .bg(if on { theme.wash(Tone::Accent) } else { colors.hover })
                    .text_color(if on { colors.accent } else { colors.text })
                    .when(on && self.multiple, |made| made.child(Icon::new("check").size(Size::Xs)))
                    .children(opt.icon.clone().map(|icon| Icon::new(icon).size(Size::S)))
                    .child(div().min_w_0().truncate().child(opt.label.clone()))
            }
        }).collect::<Vec<_>>();

        let multiple = self.multiple;
        div()
            .id(self.id)
            .role(if multiple { Role::Group } else { Role::RadioGroup })
            .aria_label(self.name)
            .aria_disabled(off)
            .w_full()
            .min_w_0()
            .flex()
            .map(|made| if self.cards { made.flex_col() } else { made.flex_wrap() })
            .gap(theme.space(Size::S))
            .children(items)
            .bg(transparent_black())
            .when(off, |made| made.opacity(FADED))
            .when(!off && count > 0, |made| {
                made.track_focus(&handle.clone().tab_stop(true)).on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let Some(key) = plain_key(event).filter(|_| handle.is_focused(window)) else {
                        return;
                    };
                    if let Some(next) = step_index(key, at, count) {
                        if multiple {
                            state.update(cx, |state, cx| {
                                state.1 = Some(next);
                                cx.notify();
                            });
                        } else {
                            choose(next, window, cx);
                        }
                    } else if let Some(next) = digit(key, count) {
                        choose(next, window, cx);
                    } else if key == "space" || (key == "enter" && multiple) {
                        choose(at, window, cx);
                    } else {
                        return;
                    }
                    cx.stop_propagation();
                })
            })
    }
}

#[cfg(test)]
mod tests;
