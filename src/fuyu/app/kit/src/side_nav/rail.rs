use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px};

use super::{APART, GAP, NavItem, NavSection, ROUND, ROW, SIDE};
use crate::{control::{Choose, Tip, plain_key, ring_width, step_index}, icon::{Icon, IconSource}, theme::{Size, Theme, Tone, lively, unit}};

type Open = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct NavRail {
    id: ElementId,
    picked: SharedString,
    sections: Vec<NavSection>,
    foot: Vec<NavItem>,
    foot_action: Option<AnyElement>,
    on_pick: Option<Choose<SharedString>>,
    on_group: Option<Open>,
}

impl NavRail {
    pub fn new(id: impl Into<ElementId>, picked: impl Into<SharedString>) -> Self {
        Self { id: id.into(), picked: picked.into(), sections: Vec::new(), foot: Vec::new(), foot_action: None, on_pick: None, on_group: None }
    }

    pub fn section(mut self, section: NavSection) -> Self {
        self.sections.push(section);
        self
    }

    pub fn foot(mut self, item: NavItem) -> Self {
        self.foot.push(item);
        self
    }

    pub fn foot_action(mut self, action: impl IntoElement) -> Self {
        self.foot_action = Some(action.into_any_element());
        self
    }

    pub fn on_pick(mut self, pick: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(pick));
        self
    }

    pub fn on_group(mut self, open: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_group = Some(Rc::new(open));
        self
    }
}

fn spot(id: ElementId, icon: Option<IconSource>, name: SharedString, picked: bool, focus: &FocusHandle, tab_stop: bool, theme: &Rc<Theme>) -> gpui::Stateful<gpui::Div> {
    let colors = theme.colors;
    let tone = if picked { Tone::Plain } else { Tone::Dim };
    div()
        .id(id)
        .relative()
        .flex_none()
        .w_full()
        .h(unit(ROW))
        .rounded(unit(ROUND))
        .border(ring_width(theme))
        .border_color(if picked { colors.edge_on } else { gpui::transparent_black() })
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .track_focus(&focus.clone().tab_stop(tab_stop))
        .focus_visible(move |style| style.border_color(colors.focus))
        .when(picked, |made| made.bg(colors.hover))
        .when(!picked, |made| made.hover(move |style| style.bg(colors.hover.opacity(0.5))))
        .aria_label(name.clone())
        .tip(name, theme)
        .children(icon.map(|icon| Icon::new(icon).size(Size::M).paint(tone)))
}

fn row(item: &NavItem, picked: bool, on_pick: Option<&Choose<SharedString>>, focus: &FocusHandle, tab_stop: bool, theme: &Rc<Theme>) -> impl IntoElement + use<> {
    let (id, key_id, pick, key_pick) = (item.id.clone(), item.id.clone(), on_pick.cloned(), on_pick.cloned());
    let name = item.mark.as_ref().map_or_else(|| item.label.clone(), |mark| format!("{} · {}", item.label, mark.says).into());
    spot(ElementId::from(item.id.clone()), item.icon.clone(), name, picked, focus, tab_stop, theme)
        .role(Role::Tab)
        .aria_selected(picked)
        .on_click(move |_, window, cx| {
            if let Some(pick) = &pick {
                pick(id.clone(), window, cx);
            }
        })
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if matches!(plain_key(event), Some("enter" | "space")) && !event.is_held {
                cx.stop_propagation();
                if let Some(pick) = &key_pick {
                    pick(key_id.clone(), window, cx);
                }
            }
        })
        .children(item.mark.as_ref().map(|mark| {
            div().absolute().top(unit(5.0)).right(unit(6.0)).size(unit(6.0)).rounded_full().bg(theme.tone(mark.tone))
        }))
}

fn divider(top: f32, theme: &Theme) -> impl IntoElement + use<> {
    div().absolute().top(unit(top)).left(unit(SIDE * 2.0)).right(unit(SIDE * 2.0)).h(px(1.0)).bg(theme.colors.line)
}

impl RenderOnce for NavRail {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, picked, sections, foot, foot_action, on_pick, on_group } = self;
        let theme = Theme::of(cx);
        let live = lively(cx);
        let count: usize = sections.iter().map(|section| usize::from(!section.title.is_empty()) + section.items.len()).sum::<usize>() + foot.len();
        let handles = window.use_keyed_state((id.clone(), "spots"), cx, |_, _| Vec::<FocusHandle>::new());
        handles.update(cx, |handles, cx| handles.resize_with(count, || cx.focus_handle()));
        let handles = handles.read(cx).clone();
        let mut cursor = 0usize;
        let mut list = div().w_full().px(unit(SIDE)).pb(unit(SIDE)).flex().flex_col();
        for (at, section) in sections.into_iter().enumerate() {
            let title = (!section.title.is_empty()).then(|| {
                let (open, key_open) = (on_group.clone(), on_group.clone());
                let handle = &handles[cursor];
                cursor += 1;
                spot(ElementId::from(("group", at)), section.icon.clone(), section.title.clone(), false, handle, live, &theme)
                    .role(Role::Button)
                    .on_click(move |_, window, cx| {
                        if let Some(open) = &open {
                            open(window, cx);
                        }
                    })
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        if matches!(plain_key(event), Some("enter" | "space")) && !event.is_held {
                            cx.stop_propagation();
                            if let Some(open) = &key_open {
                                open(window, cx);
                            }
                        }
                    })
            });
            let items: Vec<_> = section.items.iter().map(|item| {
                let handle = &handles[cursor];
                cursor += 1;
                row(item, item.id == picked, on_pick.as_ref(), handle, live, &theme)
            }).collect();
            list = list.child(
                div()
                    .relative()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(unit(GAP))
                    .when(at > 0, |made| made.pt(unit(APART)).child(divider(APART * 0.5, &theme)))
                    .children(title)
                    .children(items),
            );
        }
        let foot = (!foot.is_empty()).then(|| {
            let items: Vec<_> = foot.iter().map(|item| {
                let handle = &handles[cursor];
                cursor += 1;
                row(item, item.id == picked, on_pick.as_ref(), handle, live, &theme)
            }).collect();
            div()
                .relative()
                .flex_none()
                .w_full()
                .p(unit(SIDE))
                .flex()
                .flex_col()
                .gap(unit(GAP))
                .child(divider(SIDE * 0.5, &theme))
                .children(foot_action.map(|action| div().flex_none().w_full().h(unit(ROW)).child(action)))
                .children(items)
        });
        div()
            .id(id)
            .role(Role::TabList)
            .size_full()
            .flex()
            .flex_col()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let Some(key) = plain_key(event) else { return };
                let Some(at) = handles.iter().position(|handle| handle.is_focused(window)) else { return };
                if let Some(to) = step_index(key, at, handles.len()) {
                    cx.stop_propagation();
                    window.focus(&handles[to], cx);
                }
            })
            .child(div().id("rows").flex_1().min_h_0().w_full().overflow_y_scroll().child(list))
            .children(foot)
    }
}
