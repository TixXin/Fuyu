use std::rc::Rc;

use gpui::{App, ElementId, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Toggled, Window, div, prelude::FluentBuilder, px, rgb, transparent_black};

use crate::{control::{Cut, Lettered, Press}, icon::Icon, theme::{Radius, Size, Theme, lively, unit}, tween::Tween};

const LIGHT_INK: u32 = 0xf8_f6f0;
const DARK_INK: u32 = 0x18_181e;
const TALL: f32 = 58.0;
const AROUND: f32 = 4.0;
const EDGE: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub base: u32,
    pub accent: u32,
}

impl Colors {
    fn ink(self) -> u32 {
        let [_, red, green, blue] = self.base.to_be_bytes().map(f32::from);
        if red.mul_add(0.299, green.mul_add(0.587, blue * 0.114)) > 140.0 { DARK_INK } else { LIGHT_INK }
    }
}

type Hover = Rc<dyn Fn(bool, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct LookCard {
    id: ElementId,
    name: SharedString,
    colors: Colors,
    family: Option<SharedString>,
    radius: f32,
    picked: bool,
    focus: Option<FocusHandle>,
    place: Option<(usize, usize)>,
    on_press: Option<Press>,
    on_hover: Option<Hover>,
}

impl LookCard {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, colors: Colors) -> Self {
        Self { id: id.into(), name: name.into(), colors, family: None, radius: 24.0, picked: false, focus: None, place: None, on_press: None, on_hover: None }
    }

    pub fn family(mut self, family: Option<impl Into<SharedString>>) -> Self {
        self.family = family.map(Into::into);
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn picked(mut self, picked: bool) -> Self {
        self.picked = picked;
        self
    }

    pub fn on_hover(mut self, hover: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Rc::new(hover));
        self
    }

    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(press));
        self
    }
}

impl RenderOnce for LookCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, name, colors, family, radius, picked, focus: held, place, on_press, on_hover } = self;
        let theme = Theme::of(cx);
        let lit = window.use_keyed_state((id.clone(), "lit"), cx, |_, _| Tween::new(f32::from(u8::from(picked))));
        lit.update(cx, |lit, cx| lit.aim(f32::from(u8::from(picked)), cx));
        let lit = lit.read(cx).now(window, cx);
        let (accent, ink) = (rgb(colors.accent), rgb(colors.ink()));
        let low = unit((radius * 0.5).clamp(6.0, 17.0));
        let island = div()
            .w(gpui::relative(0.76))
            .h(unit(34.0))
            .rounded_bl(low)
            .rounded_br(low)
            .bg(rgb(colors.base))
            .px(unit(9.0))
            .flex()
            .items_center()
            .justify_between()
            .when_some(family, |made, family| made.font_family(family))
            .child(div().flex_none().size(unit(12.0)).rounded_full().border(unit(2.5)).border_color(accent))
            .child(div().min_w_0().cut().sized(&theme, Size::S).font_weight(FontWeight::SEMIBOLD).text_color(ink).child("09:41"))
            .child(div().flex_none().w(unit(10.0)).h(unit(4.0)).rounded_full().bg(accent));
        let focus = theme.colors.focus;
        let edge = theme.colors.accent.opacity(lit);
        let art = div()
            .relative()
            .w_full()
            .h(unit(TALL))
            .rounded(theme.radius(Radius::Medium))
            .overflow_hidden()
            .bg(theme.colors.press)
            .flex()
            .justify_center()
            .items_start()
            .child(island)
            .child(div().absolute().inset_0().rounded(theme.radius(Radius::Medium)).border(px(2.0)).border_color(edge));
        let label = div()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(unit(4.0))
            .sized(&theme, Size::S)
            .text_color(if picked { theme.colors.text } else { theme.colors.dim })
            .when(picked, |made| made.child(Icon::new("check").size(Size::Xs)))
            .child(div().min_w_0().cut().child(name.clone()));
        div()
            .id(id)
            .role(Role::RadioButton)
            .aria_label(name)
            .aria_toggled(if picked { Toggled::True } else { Toggled::False })
            .when_some(place, |made, (at, all)| made.aria_position_in_set(at).aria_size_of_set(all))
            .w_full()
            .min_w_0()
            .p(unit(AROUND))
            .rounded(theme.radius(Radius::Large))
            .border(px(EDGE))
            .border_color(transparent_black())
            .flex()
            .flex_col()
            .gap(theme.space(Size::S))
            .cursor_pointer()
            .map(|made| match held {
                Some(handle) => made.track_focus(&handle),
                None => made.tab_index(0).tab_stop(lively(cx)),
            })
            .focus_visible(move |style| style.border_color(focus))
            .hover({
                let hover = theme.colors.hover;
                move |style| style.bg(hover)
            })
            .active(|style| style.opacity(0.7))
            .when_some(on_hover, |made, hover| made.on_hover(move |over, window, cx| hover(*over, window, cx)))
            .when_some(on_press, |made, press| made.on_click(move |_, window, cx| press(window, cx)))
            .child(art)
            .child(label)
    }
}

#[derive(IntoElement)]
pub struct LookWall {
    id: ElementId,
    name: SharedString,
    columns: u16,
    cards: Vec<LookCard>,
}

impl LookWall {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, columns: u16) -> Self {
        Self { id: id.into(), name: name.into(), columns: columns.max(1), cards: Vec::new() }
    }

    pub fn cards(mut self, cards: impl IntoIterator<Item = LookCard>) -> Self {
        self.cards.extend(cards);
        self
    }
}

fn stepped(key: &str, at: usize, columns: usize, count: usize) -> Option<usize> {
    let to = match key {
        "left" => at.checked_sub(1)?,
        "right" => at + 1,
        "up" => at.checked_sub(columns)?,
        "down" => at + columns,
        "home" => 0,
        "end" => count.checked_sub(1)?,
        _ => return None,
    };
    (to < count).then_some(to)
}

impl RenderOnce for LookWall {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, name, columns, cards } = self;
        let gap = Theme::of(cx).space(Size::Xs);
        let count = cards.len();
        let handles = window.use_keyed_state((id.clone(), "cards"), cx, |_, _| Vec::<FocusHandle>::new());
        handles.update(cx, |handles, cx| handles.resize_with(count, || cx.focus_handle()));
        let handles = handles.read(cx).clone();
        let entry = handles.iter().position(|handle| handle.is_focused(window))
            .or_else(|| cards.iter().position(|card| card.picked)).unwrap_or(0);
        let live = lively(cx);
        let hovers: Vec<_> = cards.iter().map(|card| card.on_hover.clone()).collect();
        let tried = window.use_keyed_state((id.clone(), "tried"), cx, |_, _| None::<usize>);
        if let Some(at) = *tried.read(cx) && !handles.iter().any(|handle| handle.is_focused(window)) {
            tried.update(cx, |tried, _| *tried = None);
            if let Some(hover) = hovers.get(at).cloned().flatten() {
                window.defer(cx, move |window, cx| hover(false, window, cx));
            }
        }
        let cards = cards.into_iter().zip(handles.clone()).enumerate().map(|(at, (mut card, handle))| {
            card.place = Some((at + 1, count));
            card.focus = Some(handle.tab_index(0).tab_stop(live && at == entry));
            div().min_w_0().child(card)
        }).collect::<Vec<_>>();
        let grid = div()
            .id(id)
            .role(Role::RadioGroup)
            .aria_label(name)
            .mx(unit(-AROUND - EDGE))
            .grid()
            .grid_cols(columns)
            .gap(gap)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let Some(at) = handles.iter().position(|handle| handle.is_focused(window)) else { return };
                if let Some(to) = stepped(&event.keystroke.key, at, columns.into(), count) {
                    cx.stop_propagation();
                    window.focus(&handles[to], cx);
                    tried.update(cx, |tried, _| *tried = Some(to));
                    for (at, over) in [(at, false), (to, true)] {
                        if let Some(hover) = &hovers[at] {
                            hover(over, window, cx);
                        }
                    }
                    window.refresh();
                }
            })
            .children(cards);
        div().w_full().child(grid)
    }
}

#[cfg(test)]
mod tests;
