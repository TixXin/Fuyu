use app_kit::{
    Radius, Reached, Size, Theme, Tone,
    icon::{Icon, IconSource},
};
use app_shell_core::wing::{Density, StripLook, View, WingSettings};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Toggled, div, prelude::FluentBuilder, px, transparent_black,
};

use super::{SideWing, drawer::Drawer};
use crate::{letters::lettered, words::Word};

struct Item {
    key: SharedString,
    name: SharedString,
    icon: IconSource,
    active: Option<bool>,
    lit: bool,
    tone: Option<Tone>,
}

fn items(wing: &SideWing) -> Vec<Item> {
    let drawn = wing.view.view() == View::Drawer;
    let active = wing.active().map(|page| page.key.clone()).filter(|_| drawn);
    let pages = wing.pages.iter().map(|page| Item {
        key: page.key.clone(),
        name: page.title.clone(),
        icon: page.icon.clone(),
        active: Some(active.as_ref() == Some(&page.key)),
        lit: false,
        tone: None,
    });
    let buttons = wing.buttons.iter().map(|button| Item {
        key: button.key.clone(),
        name: button.name.clone(),
        icon: button.icon.clone(),
        active: None,
        lit: button.active,
        tone: button.tone,
    });
    pages.chain(buttons).collect()
}

fn item(
    item: Item,
    settings: &WingSettings,
    theme: &Theme,
    cx: &mut Context<Drawer>,
) -> AnyElement {
    let compact = settings.density == Density::Compact;
    let named = settings.strip_look == StripLook::Label;
    let height = match (named, compact) {
        (false, true) => 36.0,
        (false, false) => 40.0,
        (true, true) => 48.0,
        (true, false) => 54.0,
    };
    let chosen = item.active == Some(true) || item.lit;
    let paint = item.tone.unwrap_or(if chosen { Tone::Accent } else { Tone::Dim });
    let (hover, over, focus) = (
        theme.colors.hover,
        theme.colors.edge_over,
        theme.colors.focus,
    );
    let (hovered, pressed) = (item.key.clone(), item.key.clone());
    let is_page = item.active.is_some();
    let name = named.then(|| {
        div()
            .w_full()
            .px(px(2.0))
            .text_size(theme.text_size(Size::Xs))
            .line_height(theme.line_height(Size::Xs))
            .text_center()
            .truncate()
            .when(!chosen, |name| name.text_color(theme.colors.dim))
            .child(item.name.clone())
    });
    div()
        .id(item.key)
        .role(if is_page { Role::Tab } else { Role::Button })
        .aria_label(item.name)
        .when(is_page, |made| made.aria_selected(chosen))
        .when(item.lit, |made| made.aria_toggled(Toggled::True))
        .tab_index(0)
        .w_full()
        .h(px(height))
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(2.0))
        .overflow_hidden()
        .rounded(theme.radius(Radius::Medium))
        .border_1()
        .border_color(transparent_black())
        .focus_visible(move |style| style.border_color(focus))
        .cursor_pointer()
        .when(chosen, |made| {
            made.bg(theme.colors.press)
                .border_color(theme.colors.edge_on)
        })
        .when(!chosen, |made| {
            made.hover(move |style| style.bg(hover).border_color(over))
        })
        .child(Icon::new(item.icon).size(Size::M).paint(paint))
        .children(name)
        .on_hover(cx.listener(move |drawer, over: &bool, _, cx| {
            let page = (*over && is_page).then(|| hovered.clone());
            drawer.ask(cx, |wing, cx| wing.over_item(page.as_ref(), cx));
        }))
        .on_activate(cx.listener(move |drawer, _, _, cx| {
            let key = pressed.clone();
            drawer.ask(cx, |wing, cx| wing.pick(&key, is_page, cx));
        }))
        .into_any_element()
}

pub fn strip(
    wing: &SideWing,
    theme: &Theme,
) -> impl FnOnce(&mut Context<Drawer>) -> AnyElement + use<> {
    let (items, settings, theme) = (items(wing), wing.settings.clone(), theme.clone());
    move |cx| {
        let gap = if settings.density == Density::Compact {
            3.0
        } else {
            5.0
        };
        let made: Vec<_> = items
            .into_iter()
            .map(|one| item(one, &settings, &theme, cx))
            .collect();
        lettered(&theme)
            .id("side-strip")
            .role(Role::TabList)
            .aria_label(Word::Pages.shared(theme.lang))
            .size_full()
            .px(px(4.0))
            .py(px(8.0))
            .flex()
            .flex_col()
            .gap(px(gap))
            .overflow_y_scroll()
            .rounded(px(settings.radius as f32))
            .bg(theme.colors.base)
            .border_1()
            .border_color(theme.colors.line_strong)
            .children(made)
            .into_any_element()
    }
}
