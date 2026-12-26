use app_kit::{
    Size, Theme, Tone,
    button::{Button, ButtonStyle},
    context_menu::{MenuButton, MenuGroup, MenuItem, MenuSpec},
    icon::Icon,
    stack::Stack,
    unit,
};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

use super::SettingsWindow;
use crate::{Word, pages::{self, GROUPS, Group, Page}};

impl SettingsWindow {
    pub(super) fn link(&self, page: &'static str, label: SharedString, cx: &Context<Self>) -> Button {
        let this = cx.entity().downgrade();
        Button::new(page, label)
            .style(ButtonStyle::Ghost)
            .on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.turn(page, None, window, cx));
            })
    }

    fn compact(&self, group: &'static Group, selected: bool, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let first = &group.pages[0];
        let name = group.title(self.lang);
        let this = cx.entity().downgrade();
        let button = if group.pages.len() == 1 {
            Button::icon_only(first.id, first.icon, name)
                .tone(if selected { Tone::Accent } else { Tone::Plain })
                .size(Size::L)
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.turn(first.id, None, window, cx));
                })
                .into_any_element()
        } else {
            let items = group.pages.iter()
                .filter(|page| page.is_listed(&self.facts))
                .map(|page| MenuItem::new(page.id, page.title(self.lang))
                    .icon(page.icon).checked(self.page == page.id))
                .collect();
            let menu = MenuSpec::new(name.clone(), vec![MenuGroup::new(items)]);
            MenuButton::new(first.id, move |_, _| menu.clone())
                .icon(first.icon)
                .size(Size::L)
                .name(name)
                .on_pick(move |id, window, cx| {
                    if let Some(page) = pages::find(&id) {
                        let _ = this.update(cx, |this, cx| this.turn(page.id, None, window, cx));
                    }
                })
                .into_any_element()
        };
        div()
            .flex_none()
            .h(px(40.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.0))
            .when(selected, |made| made.bg(theme.colors.selection))
            .child(button)
            .into_any_element()
    }

    fn item(
        &self,
        page: &'static Page,
        group: Option<&'static Group>,
        selected: bool,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let top = group.is_some();
        let title = group.map_or_else(|| page.title(self.lang), |group| group.title(self.lang));
        let expands = group.is_some_and(|group| group.pages.len() > 1);
        let colors = theme.colors;
        let this = cx.entity().downgrade();
        div()
            .id(SharedString::from(format!("nav-{top}-{}", page.id)))
            .role(Role::Tab)
            .aria_label(title.clone())
            .aria_selected(selected)
            .when(expands, |made| made.aria_expanded(selected))
            .focusable()
            .tab_stop(true)
            .flex_none()
            .w_full()
            .min_h(px(if top { 40.0 } else { 32.0 }))
            .px(px(8.0))
            .py(px(4.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_size(unit(if top { 14.0 } else { 13.0 }) * theme.font_scale)
            .line_height(unit(20.0 * theme.font_scale))
            .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .text_color(if selected { colors.text } else { colors.dim })
            .rounded(px(8.0))
            .border_2()
            .border_color(colors.surface)
            .when(top && selected, |made| made.bg(colors.selection))
            .when(!selected, |made| made.hover(move |style| style.bg(colors.hover)))
            .active(move |style| style.bg(colors.press))
            .focus_visible(move |style| style.border_color(colors.focus))
            .cursor_pointer()
            .map(|made| {
                if top {
                    made.child(Icon::new(page.icon).paint(if selected { Tone::Accent } else { Tone::Dim }))
                } else {
                    made.child(div().flex_none().w(px(20.0)).flex().justify_center()
                        .when(selected, |made| made.child(div().size(px(6.0)).rounded_full().bg(colors.accent))))
                }
            })
            .child(div().min_w_0().flex_1().child(title))
            .when(expands, |made| made.child(
                Icon::new(if selected { "chevron-down" } else { "chevron-right" })
                    .size(Size::S).paint(Tone::Dim),
            ))
            .on_click(move |_, window, cx| {
                let _ = this.update(cx, |this, cx| this.turn(page.id, None, window, cx));
            })
            .into_any_element()
    }

    pub(super) fn side(&self, narrow: bool, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let current = self.shown().group().pages[0].id;
        let mut rows = Vec::new();
        for group in GROUPS {
            let first = &group.pages[0];
            let active = current == first.id;
            if narrow {
                rows.push(self.compact(group, active, theme, cx));
                continue;
            }
            rows.push(self.item(first, Some(group), active, theme, cx));
            if active && group.pages.len() > 1 {
                for page in group.pages.iter().filter(|page| page.is_listed(&self.facts)) {
                    rows.push(self.item(page, None, self.page == page.id, theme, cx));
                }
            }
        }
        div()
            .id("side")
            .role(Role::TabList)
            .aria_label(Word::Pages.shared(self.lang))
            .size_full()
            .flex()
            .flex_col()
            .rounded(px(12.0))
            .bg(theme.colors.surface)
            .p(px(if narrow { 4.0 } else { 8.0 }))
            .on_key_down(|event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "up" => window.focus_prev(cx),
                    "down" => window.focus_next(cx),
                    _ => return,
                }
                cx.stop_propagation();
            })
            .child(Stack::new("navigation").scrolls(true).gap(Size::Xs).children(rows))
            .into_any_element()
    }
}
