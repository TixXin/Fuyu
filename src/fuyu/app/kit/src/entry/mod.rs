use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, FocusHandle, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, transparent_black};

use crate::{badge::Badge, control::{Cut, Lettered, Press}, icon::{Icon, IconSource}, theme::{Size, Theme, Tone, lively, unit}};

#[derive(IntoElement)]
pub struct Entry {
    id: ElementId,
    title: SharedString,
    name: Option<SharedString>,
    focus: Option<FocusHandle>,
    note: SharedString,
    icon: Option<IconSource>,
    badges: Vec<(SharedString, Tone)>,
    after: Vec<AnyElement>,
    on_press: Option<Press>,
}

impl Entry {
    pub const ROUND: f32 = 10.0;
    pub const HEIGHT: f32 = 58.0;

    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self { id: id.into(), title: title.into(), name: None, focus: None, note: SharedString::default(), icon: None, badges: Vec::new(), after: Vec::new(), on_press: None }
    }

    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn focus(mut self, handle: FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }

    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = note.into();
        self
    }

    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn badge(mut self, words: impl Into<SharedString>, tone: Tone) -> Self {
        self.badges.push((words.into(), tone));
        self
    }

    pub fn after(mut self, after: impl IntoElement) -> Self {
        self.after.push(after.into_any_element());
        self
    }

    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(press));
        self
    }
}

impl RenderOnce for Entry {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, title, name, focus, note, icon, badges, after, on_press } = self;
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let heading = div()
            .flex()
            .items_center()
            .gap(unit(8.0))
            .child(div().min_w_0().cut().sized(&theme, Size::M).child(title.clone()))
            .children(badges.into_iter().map(|(words, tone)| div().flex_none().child(Badge::text(words).paint(tone))));
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(unit(1.0))
            .child(heading)
            .when(!note.is_empty(), |made| made.child(div().cut().sized(&theme, Size::S).text_color(colors.dim).child(note)));
        div()
            .id(id)
            .w_full()
            .h(unit(Self::HEIGHT))
            .px(unit(12.0))
            .rounded(unit(Self::ROUND))
            .border(px(1.5))
            .border_color(transparent_black())
            .flex()
            .items_center()
            .gap(unit(14.0))
            .when_some(on_press, |made, press| {
                made.role(Role::Button)
                    .aria_label(name.unwrap_or(title))
                    .map(|made| match focus {
                        Some(handle) => made.track_focus(&handle.tab_index(0).tab_stop(lively(cx))),
                        None => made.tab_index(0).tab_stop(lively(cx)),
                    })
                    .focus_visible(move |style| style.border_color(colors.focus))
                    .cursor_pointer()
                    .hover(move |style| style.bg(colors.hover.opacity(0.5)))
                    .on_click(move |_, window, cx| press(window, cx))
            })
            .children(icon.map(|icon| Icon::new(icon).size(Size::L).paint(Tone::Dim)))
            .child(words)
            .child(div().id("after").flex_none().flex().items_center().gap(unit(8.0)).on_click(|_, _, cx| cx.stop_propagation()).children(after))
    }
}

#[cfg(test)]
mod tests;
