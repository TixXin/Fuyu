use std::rc::Rc;

use app_kit::{
    Theme, Word,
    context_menu::{MenuButton, MenuGroup, MenuItem, MenuSpec},
};
use fuyu_view as view;
use gpui::{AnyElement, App, IntoElement, SharedString};
use serde_json::Value;

use crate::{at::At, convert};

fn item(made: &view::MenuItem, at: &At) -> MenuItem {
    MenuItem {
        id: made.id.clone().into(),
        label: made.label.clone().into(),
        hint: made.hint.clone().into(),
        note: SharedString::default(),
        icon: made.icon.as_ref().map(|source| convert::icon(source, at)),
        shortcut: made.shortcut.clone().into(),
        checked: made.checked,
        stays: made.stays,
        danger: made.danger,
        disabled: made.disabled,
        inside: groups(&made.inside, at),
    }
}

fn groups(made: &[view::MenuGroup], at: &At) -> Vec<MenuGroup> {
    made.iter().map(|group| MenuGroup::titled(group.title.clone(), group.items.iter().map(|one| item(one, at)).collect())).collect()
}

pub(crate) fn spec(made: &view::Menu, at: &At, cx: &App) -> MenuSpec {
    let name = if made.name.is_empty() { Word::Others.shared(Theme::of(cx).lang) } else { made.name.clone().into() };
    MenuSpec { name, groups: groups(&made.groups, at), search: made.search }
}

pub(super) fn button(made: &view::Menu, id: SharedString, at: &At) -> AnyElement {
    let made = Rc::new(made.clone());
    let (menu, within) = (Rc::clone(&made), at.clone());
    let mut button = MenuButton::new(id, move |_, cx| spec(&menu, &within, cx)).name(made.name.clone()).label(made.label.clone()).size(convert::size(made.size));
    if let Some(source) = &made.icon {
        button = button.icon(convert::icon(source, at));
    }
    let at = at.clone();
    button
        .on_pick(move |picked, _, _| {
            if let Some(item) = made.find(|item| item.id == picked.as_ref()) {
                at.act(&item.on, item.checked.map(|checked| Value::Bool(!checked)));
            }
        })
        .into_any_element()
}
