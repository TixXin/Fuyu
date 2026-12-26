mod state;

use gpui::{App, ElementId, Entity, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, transparent_black};

use crate::{control::{Lettered, by_keyboard}, icon::{Icon, IconSource}, theme::{Size, Theme, Tone, lively, unit}};

pub use state::{NavPicked, NavState};

pub(crate) const ROW: f32 = 30.0;
pub(crate) const GAP: f32 = 2.0;
pub(crate) const TITLE: f32 = ROW + GAP;
pub(crate) const APART: f32 = 10.0;
pub(crate) const SIDE: f32 = 8.0;
const ROUND: f32 = 8.0;
const INSIDE: f32 = 10.0;
const LINE_AT: f32 = INSIDE + 8.0;
const INDENT: f32 = LINE_AT + 7.0;

#[derive(Clone, Debug)]
pub struct NavItem {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<IconSource>,
}

#[derive(Clone, Debug, Default)]
pub struct NavSection {
    pub id: Option<SharedString>,
    pub title: SharedString,
    pub icon: Option<IconSource>,
    pub items: Vec<NavItem>,
    pub empty: SharedString,
}

#[derive(IntoElement)]
pub struct SideNav {
    id: ElementId,
    state: Entity<NavState>,
    sections: Vec<NavSection>,
    foot: Vec<NavItem>,
}

impl NavItem {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self { id: id.into(), label: label.into(), icon: None }
    }

    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon = Some(icon.into());
        self
    }
}

impl NavSection {
    pub fn new(items: impl IntoIterator<Item = NavItem>) -> Self {
        Self { items: items.into_iter().collect(), ..Self::default() }
    }

    pub fn titled(mut self, title: impl Into<SharedString>) -> Self {
        self.title = title.into();
        self
    }

    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn picks(mut self, id: impl Into<SharedString>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn empty(mut self, words: impl Into<SharedString>) -> Self {
        self.empty = words.into();
        self
    }

    pub(crate) fn height(&self) -> f32 {
        let rows = if self.items.is_empty() { usize::from(!self.empty.is_empty()) } else { self.items.len() };
        ((ROW + GAP) * rows as f32 - GAP).max(0.0)
    }
}

impl SideNav {
    pub fn new(id: impl Into<ElementId>, state: &Entity<NavState>) -> Self {
        Self { id: id.into(), state: state.clone(), sections: Vec::new(), foot: Vec::new() }
    }

    pub fn section(mut self, section: NavSection) -> Self {
        self.sections.push(section);
        self
    }

    pub fn foot(mut self, item: NavItem) -> Self {
        self.foot.push(item);
        self
    }
}

fn row(item: &NavItem, picked: bool, state: &Entity<NavState>, theme: &Theme) -> impl IntoElement + use<> {
    let colors = theme.colors;
    let (id, press) = (item.id.clone(), state.clone());
    let tone = if picked { Tone::Plain } else { Tone::Dim };
    div()
        .id(ElementId::from(item.id.clone()))
        .role(Role::Tab)
        .aria_label(item.label.clone())
        .aria_selected(picked)
        .flex_none()
        .w_full()
        .h(unit(ROW))
        .px(unit(INSIDE))
        .rounded(unit(ROUND))
        .flex()
        .items_center()
        .gap(unit(9.0))
        .cursor_pointer()
        .text_color(theme.tone(tone))
        .when(!picked, |made| made.hover(move |style| style.bg(colors.hover.opacity(0.5)).text_color(colors.text)))
        .on_click(move |_, _, cx| press.update(cx, |state, cx| state.pick(&id, cx)))
        .children(item.icon.clone().map(|icon| Icon::new(icon).size(Size::M).paint(tone)))
        .child(div().flex_1().min_w_0().truncate().sized(theme, Size::M).child(item.label.clone()))
}

impl RenderOnce for SideNav {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, state, sections, foot } = self;
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let order = state::order(&sections, &foot, state.read(cx));
        state.update(cx, |state, cx| state.settle(&sections, &foot, cx));
        let now = state.read(cx);
        let (picked, handle, scroll) = (now.picked().clone(), now.handle.clone(), now.scroll.clone());
        let ringed = by_keyboard(&handle, window);
        let one = f32::from(window.rem_size()) / 16.0;
        let seen = f32::from(scroll.bounds().size.height) / one;
        if seen <= 0.0 {
            window.request_animation_frame();
        }
        let above = f32::from(scroll.offset().y) / one;
        let foot_height = if foot.is_empty() { 0.0 } else { SIDE * 2.0 + (ROW + GAP) * foot.len() as f32 - GAP };
        let pill = now.pill(window, cx);
        let reach = foot_height * pill.as_ref().map_or(0.0, |pill| pill.in_foot);
        let pill = pill.map(|state::Pill { at, inside, in_foot }| div()
            .absolute()
            .left(unit(SIDE + INDENT * inside))
            .right(unit(SIDE))
            .top(unit(at + above * (1.0 - in_foot) + seen * in_foot))
            .h(unit(ROW))
            .rounded(unit(ROUND))
            .bg(colors.hover)
            .border(px(1.5))
            .border_color(if ringed { colors.focus } else { transparent_black() }));
        let under = div().absolute().top_0().left_0().right_0().h(unit(seen + reach)).overflow_hidden().children(pill);
        let mut list = div().w_full().px(unit(SIDE)).pb(unit(SIDE));
        for (at, section) in sections.iter().enumerate() {
            let open = now.open(&section.title, window, cx);
            let title = (!section.title.is_empty()).then(|| {
                let (press, fold) = (state.clone(), state.clone());
                let (name, also, id) = (section.title.clone(), section.title.clone(), section.id.clone());
                let is_open = !now.is_folded(&section.title);
                div()
                    .id(ElementId::from((ElementId::from("title"), section.title.clone())))
                    .role(Role::Button)
                    .aria_label(section.title.clone())
                    .aria_expanded(is_open)
                    .w_full()
                    .h(unit(ROW))
                    .mb(unit(GAP))
                    .px(unit(INSIDE))
                    .rounded(unit(ROUND))
                    .flex()
                    .items_center()
                    .gap(unit(9.0))
                    .cursor_pointer()
                    .text_color(colors.text)
                    .hover(move |style| style.bg(colors.hover.opacity(0.5)))
                    .on_click(move |_, _, cx| press.update(cx, |state, cx| state.press_title(&name, id.as_ref(), cx)))
                    .children(section.icon.clone().map(|icon| Icon::new(icon).size(Size::M).paint(Tone::Dim)))
                    .child(div().flex_1().min_w_0().truncate().sized(&theme, Size::M).child(section.title.clone()))
                    .child(
                        div()
                            .id("fold")
                            .flex_none()
                            .p(unit(4.0))
                            .rounded(unit(6.0))
                            .hover(move |style| style.bg(colors.hover))
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                fold.update(cx, |state, cx| state.set_folded(&also, is_open, cx));
                            })
                            .child(Icon::new(if is_open { "chevron-down" } else { "chevron-right" }).size(Size::S).paint(Tone::Dim)),
                    )
            });
            let is_group = title.is_some();
            let line = is_group.then(|| div().absolute().left(unit(LINE_AT)).top(unit(GAP)).bottom(unit(GAP)).w(px(1.0)).bg(colors.line_strong));
            let nothing = (section.items.is_empty() && !section.empty.is_empty()).then(|| {
                div().h(unit(ROW)).px(unit(INSIDE)).flex().items_center().text_color(colors.faint).sized(&theme, Size::S).child(div().truncate().child(section.empty.clone()))
            });
            let items = section.items.iter().map(|item| row(item, item.id == picked, &state, &theme));
            list = list.child(
                div()
                    .w_full()
                    .when(at > 0, |made| made.pt(unit(APART)))
                    .children(title)
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(unit(section.height() * open))
                            .when(is_group, |made| made.pl(unit(INDENT)))
                            .overflow_hidden()
                            .opacity(open)
                            .flex()
                            .flex_col()
                            .gap(unit(GAP))
                            .children(line)
                            .children(items)
                            .children(nothing),
                    ),
            );
        }
        let keys = state.clone();
        let groups: Vec<_> = sections.iter().filter_map(|section| Some((section.id.clone()?, section.title.clone()))).collect();
        let foot = (!foot.is_empty()).then(|| div().flex_none().w_full().p(unit(SIDE)).flex().flex_col().gap(unit(GAP)).children(foot.iter().map(|item| row(item, item.id == picked, &state, &theme))));
        div()
            .id(id)
            .role(Role::TabList)
            .relative()
            .overflow_hidden()
            .track_focus(&handle.tab_index(0).tab_stop(lively(cx)))
            .size_full()
            .flex()
            .flex_col()
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                let at = order.iter().position(|id| *id == picked);
                let last = order.len().saturating_sub(1);
                let to = match event.keystroke.key.as_str() {
                    "up" => at.map_or(0, |at| at.saturating_sub(1)),
                    "down" => at.map_or(0, |at| (at + 1).min(last)),
                    way @ ("left" | "right") => {
                        if let Some(title) = groups.iter().find(|(id, _)| *id == picked).map(|(_, title)| title) {
                            cx.stop_propagation();
                            keys.update(cx, |state, cx| state.set_folded(title, way == "left", cx));
                        }
                        return;
                    }
                    "home" => 0,
                    "end" => last,
                    _ => return,
                };
                cx.stop_propagation();
                if let Some(id) = order.get(to) {
                    keys.update(cx, |state, cx| {
                        state.pick(id, cx);
                        state.show(cx);
                    });
                }
            })
            .child(under)
            .child(div().id("rows").flex_1().min_h_0().w_full().overflow_y_scroll().track_scroll(&scroll).child(list))
            .children(foot)
    }
}

#[cfg(test)]
mod tests;
