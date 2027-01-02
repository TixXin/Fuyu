mod rail;
mod state;

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Entity, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px};

use crate::{reach::Reached, badge::{Badge, BadgeKind}, control::{Choose, Cut, Lettered, Ring, Tip, by_keyboard, clipped, plain_key, ring_width}, icon::{Icon, IconSource}, theme::{Size, Theme, Tone, lively, unit}, words::Word};

pub use rail::NavRail;
pub use state::{NavPicked, NavState};

pub(crate) const ROW: f32 = 30.0;
pub(crate) const GAP: f32 = 2.0;
pub(crate) const APART: f32 = 10.0;
pub(crate) const SIDE: f32 = 8.0;
const ROUND: f32 = 8.0;
const INSIDE: f32 = 10.0;
const REACH: f32 = 26.0;
const LINE_AT: f32 = INSIDE + 8.0;
const INDENT: f32 = LINE_AT + 7.0;

#[derive(Clone, Debug)]
pub struct NavItem {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<IconSource>,
    pub act: Option<(&'static str, SharedString)>,
    pub mark: Option<NavMark>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavMark {
    pub count: u32,
    pub tone: Tone,
    pub says: SharedString,
}

#[derive(Clone, Debug, Default)]
pub struct NavSection {
    pub id: Option<SharedString>,
    pub title: SharedString,
    pub icon: Option<IconSource>,
    pub items: Vec<NavItem>,
    pub empty: SharedString,
    pub folds: bool,
}

#[derive(IntoElement)]
pub struct SideNav {
    id: ElementId,
    state: Entity<NavState>,
    sections: Vec<(ElementId, NavSection)>,
    foot: Vec<NavItem>,
    foot_action: Option<AnyElement>,
    on_act: Option<Choose<SharedString>>,
}

impl NavItem {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self { id: id.into(), label: label.into(), icon: None, act: None, mark: None }
    }

    pub fn act(mut self, icon: &'static str, name: impl Into<SharedString>) -> Self {
        self.act = Some((icon, name.into()));
        self
    }

    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn mark(mut self, mark: Option<NavMark>) -> Self {
        self.mark = mark;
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

    pub fn folds_when_short(mut self) -> Self {
        self.folds = true;
        self
    }

    pub fn empty(mut self, words: impl Into<SharedString>) -> Self {
        self.empty = words.into();
        self
    }
}

impl SideNav {
    pub fn new(id: impl Into<ElementId>, state: &Entity<NavState>) -> Self {
        Self { id: id.into(), state: state.clone(), sections: Vec::new(), foot: Vec::new(), foot_action: None, on_act: None }
    }

    pub fn section(mut self, section: NavSection) -> Self {
        let key = if let Some(id) = &section.id {
            ElementId::from((ElementId::from("page"), id.clone()))
        } else if let Some(id) = section.items.iter().map(|item| &item.id).min() {
            ElementId::from((ElementId::from("item"), id.clone()))
        } else {
            ElementId::from(("empty", self.sections.len()))
        };
        self.sections.push((key, section));
        self
    }

    pub fn keyed_section(mut self, key: impl Into<SharedString>, section: NavSection) -> Self {
        self.sections.push((ElementId::from((ElementId::from("group"), key.into())), section));
        self
    }

    pub fn on_act(mut self, act: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_act = Some(Rc::new(act));
        self
    }

    pub fn foot_action(mut self, action: impl IntoElement) -> Self {
        self.foot_action = Some(action.into_any_element());
        self
    }

    pub fn foot(mut self, item: NavItem) -> Self {
        self.foot.push(item);
        self
    }
}

fn act(item: &NavItem, focusable: bool, on_act: Option<&Choose<SharedString>>, theme: &Rc<Theme>, cx: &App) -> Option<impl IntoElement + use<>> {
    let (icon, name) = item.act.clone()?;
    let (choose, id, colors) = (on_act?.clone(), item.id.clone(), theme.colors);
    Some(div()
        .id("act")
        .role(Role::Button)
        .aria_label(name.clone())
        .when(focusable, |made| {
            made.focusable()
                .tab_stop(lively(cx))
                .ring(theme)
                .capture_key_down(|event: &KeyDownEvent, window, cx| {
                    if event.is_held && matches!(plain_key(event), Some("enter" | "space")) {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                })
        })
        .flex_none()
        .size(unit(REACH))
        .mr(unit(-6.0))
        .rounded(unit(6.0))
        .flex()
        .items_center()
        .justify_center()
        .text_color(colors.dim)
        .cursor_pointer()
        .hover(move |style| style.bg(colors.press).text_color(colors.text))
        .tip(name, theme)
        .on_activate(move |_, window, cx| {
            cx.stop_propagation();
            choose(id.clone(), window, cx);
        })
        .child(Icon::new(icon).size(Size::S)))
}

struct Around<'a> {
    nav: &'a ElementId,
    state: &'a Entity<NavState>,
    on_act: Option<&'a Choose<SharedString>>,
    theme: &'a Rc<Theme>,
}

fn row(item: &NavItem, picked: bool, live: bool, focus_act: bool, around: &Around, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let Around { nav, state, on_act, theme } = *around;
    let colors = theme.colors;
    let (words, whole) = clipped((nav.clone(), item.id.clone()), item.label.clone(), window, cx);
    let says = item.mark.as_ref().map(|mark| mark.says.clone()).unwrap_or_default();
    let tip = match (whole.is_empty(), says.is_empty()) {
        (false, false) => format!("{whole}\n{says}").into(),
        (false, true) => whole,
        _ => says,
    };
    let (id, press) = (item.id.clone(), state.clone());
    let tone = if picked { Tone::Plain } else { Tone::Dim };
    div()
        .id(ElementId::from(item.id.clone()))
        .flex_none()
        .w_full()
        .h(theme.grown(ROW))
        .px(unit(INSIDE))
        .rounded(unit(ROUND))
        .flex()
        .items_center()
        .gap(unit(9.0))
        .text_color(theme.tone(tone))
        .when(live, |made| {
            made.role(Role::Tab)
                .aria_label(item.label.clone())
                .aria_selected(picked)
                .when_some(item.mark.clone(), |made, mark| made.aria_description(mark.says))
                .tip(tip, theme)
                .cursor_pointer()
                .when(!picked, |made| made.hover(move |style| style.bg(colors.hover.opacity(0.5)).text_color(colors.text)))
                .on_activate(move |_, _, cx| press.update(cx, |state, cx| state.pick(&id, cx)))
        })
        .children(item.icon.clone().map(|icon| Icon::new(icon).size(Size::M).paint(tone)))
        .child(words.flex_1().sized(theme, Size::M))
        .children(item.mark.as_ref().map(|mark| Badge::new(BadgeKind::Count(mark.count)).paint(mark.tone)))
        .children(act(item, focus_act && live, on_act.filter(|_| live), theme, cx))
}

fn divider(top: f32, inset: f32, theme: &Theme) -> impl IntoElement + use<> {
    div().absolute().top(unit(top)).left(unit(inset)).right(unit(inset)).h(px(1.0)).bg(theme.colors.line)
}

impl RenderOnce for SideNav {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, state, sections, foot, foot_action, on_act } = self;
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let metrics = state::Metrics::new(&theme, window);
        let (bodies, keys) = state.update(cx, |state, cx| state.settle(&sections, &foot, metrics, window, cx));
        let now = state.read(cx);
        let (picked, handle, scroll) = (now.picked().clone(), now.handle.clone(), now.scroll.clone());
        let ringed = by_keyboard(&handle, window);
        let seen = f32::from(scroll.bounds().size.height);
        let above = f32::from(scroll.offset().y);
        let foot_height = if foot.is_empty() { 0.0 } else { metrics.side * 2.0 + metrics.height(foot.len()) };
        let pill = now.pill(window, cx);
        let reach = foot_height * pill.as_ref().map_or(0.0, |pill| pill.in_foot);
        let action_width = if foot_action.is_some() { ROW * theme.font_scale.max(1.0) + GAP * 2.0 } else { 0.0 };
        let pill = pill.map(|state::Pill { at, inside, in_foot }| div()
            .absolute()
            .left(unit(SIDE + INDENT * inside))
            .right(unit(SIDE + action_width * in_foot))
            .top(px(at + above * (1.0 - in_foot) + seen * in_foot))
            .h(theme.grown(ROW))
            .rounded(unit(ROUND))
            .bg(colors.hover)
            .border(ring_width(&theme))
            .border_color(if ringed { colors.focus } else { colors.edge_on }));
        let under = div().absolute().top_0().left_0().right_0().h(px(seen + reach)).overflow_hidden().children(pill);
        let around = Around { nav: &id, state: &state, on_act: on_act.as_ref(), theme: &theme };
        let has_picked_row = sections
            .iter()
            .zip(&bodies)
            .any(|((_, section), body)| body.expanded && section.items.iter().any(|item| item.id == picked))
            || foot.iter().any(|item| item.id == picked);
        let mut fallback_act = !has_picked_row && on_act.is_some();
        let mut list = div().w_full().px(unit(SIDE)).pb(unit(SIDE));
        for (at, ((key, section), body)) in sections.iter().zip(bodies).enumerate() {
            let is_open = body.expanded;
            let empty = section.items.is_empty() && !section.empty.is_empty();
            let title = (!section.title.is_empty()).then(|| {
                let (press, fold) = (state.clone(), state.clone());
                let (title_key, arrow_key, id) = (key.clone(), key.clone(), section.id.clone());
                let has_id = id.is_some();
                let focused = body.focus.as_ref().is_some_and(|handle| by_keyboard(handle, window));
                div()
                    .id(key.clone())
                    .role(Role::Button)
                    .aria_label(section.title.clone())
                    .aria_expanded(is_open)
                    .when(is_open && empty, |made| made.aria_description(section.empty.clone()))
                    .when_some(body.focus, |made, handle| made.track_focus(&handle.tab_index(0).tab_stop(lively(cx))))
                    .relative()
                    .w_full()
                    .h(theme.grown(ROW))
                    .mb(unit(GAP))
                    .px(unit(INSIDE))
                    .rounded(unit(ROUND))
                    .flex()
                    .items_center()
                    .gap(unit(9.0))
                    .cursor_pointer()
                    .text_color(colors.text)
                    .hover(move |style| style.bg(colors.hover.opacity(0.5)))
                    .on_activate(move |_, _, cx| {
                        cx.stop_propagation();
                        press.update(cx, |state, cx| state.press_title(&title_key, id.as_ref(), cx));
                    })
                    .tip(section.title.clone(), &theme)
                    .when(focused, |made| made.child(div().absolute().inset_0().rounded(unit(ROUND)).border(ring_width(&theme)).border_color(colors.focus)))
                    .children(section.icon.clone().map(|icon| Icon::new(icon).size(Size::M).paint(Tone::Dim)))
                    .child(div().flex_1().min_w_0().cut().sized(&theme, Size::M).child(section.title.clone()))
                    .child({
                        let fold_word = if is_open { Word::Less } else { Word::More }.shared(theme.lang);
                        let fold_label: SharedString = format!("{fold_word} · {}", section.title).into();
                        div()
                            .id("fold")
                            .role(Role::Button)
                            .aria_label(fold_label)
                            .aria_expanded(is_open)
                            .focusable()
                            .tab_stop(lively(cx) && has_id)
                            .flex_none()
                            .size(unit(REACH))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(unit(6.0))
                            .ring(&theme)
                            .hover(move |style| style.bg(colors.hover))
                            .capture_key_down(|event: &KeyDownEvent, window, cx| {
                                if event.is_held && matches!(plain_key(event), Some("enter" | "space")) {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                }
                            })
                            .on_activate(move |_, _, cx| {
                                cx.stop_propagation();
                                fold.update(cx, |state, cx| state.expand(&arrow_key, None, cx));
                            })
                            .child(Icon::new(if is_open { "chevron-down" } else { "chevron-right" }).size(Size::S).paint(Tone::Dim))
                    })
            });
            let is_group = title.is_some();
            let line = is_group.then(|| div().absolute().left(unit(LINE_AT)).top(unit(GAP)).bottom(unit(GAP)).w(px(1.0)).bg(colors.line_strong));
            let drawn = is_open || body.height > 0.0;
            let nothing = (drawn && empty).then(|| {
                div()
                    .id((key.clone(), "hint"))
                    .when(is_open, |made| made.role(Role::Label).aria_label(section.empty.clone()))
                    .flex_none()
                    .h(theme.grown(ROW))
                    .px(unit(INSIDE))
                    .flex()
                    .items_center()
                    .text_color(colors.faint)
                    .sized(&theme, Size::S)
                    .child(div().min_w_0().cut().child(section.empty.clone()))
            });
            let items = if drawn { &section.items[..] } else { &[] };
            let items: Vec<_> = items
                .iter()
                .map(|item| {
                    let is_picked = item.id == picked;
                    let focus_act = is_open && (is_picked || (fallback_act && item.act.is_some() && {
                        fallback_act = false;
                        true
                    }));
                    row(item, is_picked, is_open, focus_act, &around, window, cx)
                })
                .collect();
            list = list.child(
                div()
                    .w_full()
                    .relative()
                    .when(at > 0, |made| made.pt(unit(APART)).child(divider(APART * 0.5, INSIDE, &theme)))
                    .children(title)
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(body.height))
                            .when(is_group, |made| made.pl(unit(INDENT)))
                            .overflow_hidden()
                            .opacity(body.open)
                            .flex()
                            .flex_col()
                            .gap(unit(GAP))
                            .children(line)
                            .children(items)
                            .children(nothing),
                    ),
            );
        }
        let has_pages = keys.has_pages();
        let foot = (!foot.is_empty()).then(|| {
            let items: Vec<_> = foot
                .iter()
                .map(|item| {
                    let is_picked = item.id == picked;
                    let focus_act = is_picked || (fallback_act && item.act.is_some() && {
                        fallback_act = false;
                        true
                    });
                    row(item, is_picked, true, focus_act, &around, window, cx)
                })
                .collect();
            div()
                .relative()
                .flex_none()
                .w_full()
                .p(unit(SIDE))
                .flex()
                .items_center()
                .gap(unit(GAP * 2.0))
                .when(!sections.is_empty(), |made| made.child(divider(SIDE * 0.5, SIDE + INSIDE, &theme)))
                .child(div().flex_1().min_w_0().flex().flex_col().gap(unit(GAP))
                    .children(items))
                .when_some(foot_action, |made, action| made.child(div().flex_none().size(theme.grown(ROW)).child(action)))
        });
        let measured = scroll.clone();
        div()
            .on_children_prepainted(move |_, window, _| {
                if f32::from(measured.bounds().size.height) != seen {
                    window.request_animation_frame();
                }
            })
            .id(id)
            .role(Role::TabList)
            .relative()
            .overflow_hidden()
            .track_focus(&handle.tab_index(0).tab_stop(lively(cx) && has_pages))
            .size_full()
            .flex()
            .flex_col()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let Some(key) = plain_key(event) else { return };
                if matches!(key, "left" | "right") {
                    if let Some(group) = &keys.group {
                        cx.stop_propagation();
                        state.update(cx, |state, cx| state.expand(group, Some(key == "right"), cx));
                    }
                } else if let Some(id) = keys.page(key) {
                    cx.stop_propagation();
                    state.update(cx, |state, cx| {
                        state.focus(window, cx);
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
