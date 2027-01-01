use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Toggled, div, prelude::FluentBuilder};

use super::{Menu, MenuItem, Open};
use crate::{reach::Reached, control::{Cut, FADED, Lettered, Outlined}, empty::{Empty, EmptyKind}, icon::Icon, theme::{Radius, Size, Theme, Tone, unit}, words::Word};

impl Menu {
    pub(super) fn page(&self, scroll: &ScrollHandle, theme: &Theme, cx: &Context<Self>) -> (Option<AnyElement>, AnyElement) {
        let Some(open) = &self.open else { return (None, div().into_any_element()) };
        let (colors, at, search) = (theme.colors, open.at, open.search.as_ref());
        let name = open.spec.name.clone();
        let parent = open.spec.page(&open.path).and_then(|(_, parent)| parent.map(|item| item.label.clone()));
        let shown = self.shown(cx);
        let count = shown.len();
        let any = |has: fn(&MenuItem) -> bool| shown.iter().any(|(_, item)| has(item));
        let columns = (any(|item| item.checked.is_some() || item.icon.is_some()), any(|item| item.checked.is_some() && item.icon.is_some()));
        let back = open.picking.current();
        let heading = parent.map(|title| {
            div()
                .id("back")
                .role(Role::Button)
                .aria_label(format!("{} {title}", Word::Back.text(theme.lang)))
                .flex()
                .items_center()
                .gap(theme.space(Size::S))
                .h(theme.control_height(Size::M))
                .px(theme.space(Size::M))
                .border_b_1()
                .border_color(colors.line)
                .text_color(colors.dim)
                .cursor_pointer()
                .hover(move |style| style.text_color(colors.text))
                .child(Icon::new("chevron-left").size(Size::S))
                .child(div().min_w_0().cut().child(title))
                .on_activate(cx.listener(move |this, _, window, cx| {
                    if back() { this.back(window, cx); }
                }))
        });
        let body = if shown.is_empty() {
            Empty::new("none", EmptyKind::NoMatch, "").into_any_element()
        } else {
            let mut last: Option<SharedString> = None;
            let mut rows = Vec::with_capacity(count);
            let starts: Vec<bool> = starts(open, &shown, search.as_ref().is_some_and(|search| !search.read(cx).value().is_empty()));
            for (place, (title, item)) in shown.into_iter().enumerate() {
                let new = last.as_ref() != Some(&title) || starts[place];
                let line = new && place > 0;
                let words = (new && !title.is_empty()).then(|| div().px(theme.space(Size::M)).pt(theme.space(Size::Xs)).pb(unit(2.0)).sized(theme, Size::Xs).text_color(colors.faint).child(title.clone()));
                last = Some(title);
                rows.push(div().flex().flex_col().when(line, |made| made.child(div().h(unit(1.0)).my(unit(4.0)).bg(colors.line))).children(words).child(Self::row((place, count), item, at == Some(place), columns, theme, cx, self.revision)));
            }
            div().id(("items", self.revision)).role(Role::Menu).aria_label(name).aria_size_of_set(count).p(unit(4.0)).max_h(self.tallest.max(gpui::px(0.0))).overflow_y_scroll().track_scroll(scroll).children(rows).into_any_element()
        };
        (heading.map(IntoElement::into_any_element), body)
    }

    pub(super) fn image(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        self.echo.set_offset(self.scroll.offset());
        let (heading, body) = self.page(&self.echo, &theme, cx);
        div().size_full().flex().flex_col().children(heading).child(body).into_any_element()
    }

    fn row((at, count): (usize, usize), item: MenuItem, here: bool, columns: (bool, bool), theme: &Theme, cx: &Context<Self>, revision: usize) -> AnyElement {
        let colors = theme.colors;
        let folds = !item.inside.is_empty();
        let keys = item.keys();
        let words = if item.danger { theme.tone(Tone::Danger) } else { colors.text };
        div()
            .id(("item", at))
            .role(match (item.checked, item.stays) {
                (Some(_), true) => Role::MenuItemCheckBox,
                (Some(_), false) => Role::MenuItemRadio,
                _ => Role::MenuItem,
            })
            .aria_label(item.label.clone())
            .aria_position_in_set(at + 1)
            .aria_size_of_set(count)
            .aria_disabled(item.disabled)
            .when_some(item.checked, |made, checked| made.aria_toggled(Toggled::from(checked)))
            .when(folds, |made| made.aria_expanded(false))
            .when(!item.hint.is_empty(), |made| made.aria_description(item.hint.clone()))
            .when(!keys.is_empty(), |made| made.aria_keyshortcuts(keys.clone()))
            .when(here, |made| made.aria_active_descendant().bg(if item.danger { theme.wash(Tone::Danger) } else { colors.press }))
            .flex()
            .items_center()
            .gap(theme.space(Size::M))
            .px(theme.space(Size::M))
            .py(unit(5.0))
            .rounded(theme.radius(Radius::Small))
            .chosen(here, theme)
            .text_color(words)
            .when(columns.0, |made| made.child(div().w(theme.icon_size(Size::S)).flex_none().children(match (item.checked, item.stays) {
                (Some(true), true) => Some(("square-check", Tone::Accent)),
                (Some(false), true) => Some(("square", Tone::Dim)),
                (Some(true), false) => Some(("check", Tone::Accent)),
                _ => None,
            }.map(|(icon, tone)| Icon::new(icon).size(Size::S).paint(tone)).or_else(|| item.icon.clone().filter(|_| !columns.1).map(|icon| Icon::new(icon).size(Size::S))))))
            .when(columns.1, |made| made.child(div().w(theme.icon_size(Size::S)).flex_none().children(item.icon.map(|icon| Icon::new(icon).size(Size::S)))))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().cut().child(item.label))
                    .when(!item.hint.is_empty(), |made| made.child(div().sized(theme, Size::Xs).text_color(colors.dim).child(item.hint))),
            )
            .when(!item.note.is_empty(), |made| made.child(div().flex_none().pl(theme.space(Size::L)).sized(theme, Size::S).text_color(colors.dim).child(item.note)))
            .when(!keys.is_empty(), |made| made.child(div().flex_none().pl(theme.space(Size::L)).sized(theme, Size::S).text_color(colors.dim).child(keys)))
            .when(folds, |made| made.child(Icon::new("chevron-right").size(Size::S).paint(Tone::Dim)))
            .when(item.disabled, |made| made.opacity(FADED))
            .when(!item.disabled, |made| {
                made.cursor_pointer().on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if this.revision == revision {
                        this.point(at, false, cx);
                    }
                })).on_activate(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    if this.revision == revision {
                        this.point(at, false, cx);
                        this.pick(at, window, cx);
                    }
                }))
            })
            .into_any_element()
    }
}

fn starts(open: &Open, shown: &[(SharedString, MenuItem)], searching: bool) -> Vec<bool> {
    let firsts: Vec<&SharedString> = if searching { Vec::new() } else { open.spec.page(&open.path).map(|(groups, _)| groups.iter().filter_map(|group| group.items.first()).map(|item| &item.id).collect()).unwrap_or_default() };
    shown.iter().map(|(_, item)| firsts.contains(&&item.id)).collect()
}
