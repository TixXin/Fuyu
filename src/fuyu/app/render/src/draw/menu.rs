use std::rc::Weak;

use app_kit::{
    Theme, Word,
    context_menu::{MenuButton, MenuGroup, MenuItem, MenuPicked, MenuSpec},
};
use fuyu_view as view;
use gpui::{AnyElement, App, ElementId, IntoElement, RenderOnce, SharedString, Window};
use serde_json::Value;

use crate::{at::At, convert};

pub(crate) fn enabled<'a>(groups: &'a [view::MenuGroup], id: &str) -> Option<&'a view::MenuItem> {
    groups.iter().flat_map(|group| &group.items).filter(|item| !item.disabled).find_map(|item| {
        if item.inside.is_empty() { (item.id == id).then_some(item) } else { enabled(&item.inside, id) }
    })
}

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

pub(super) fn cell(node: &view::Node, id: &SharedString, at: &At) -> Option<At> {
    (matches!(node, view::Node::Stack(_) | view::Node::Menu(_)) && (id.starts_with("cell:") || id.starts_with("total:") || id.as_ref() == "empty"))
        .then(|| At { menu_cell: Some(id.clone()), ..at.clone() })
}

pub(super) fn button(made: &view::Menu, id: SharedString, at: &At) -> AnyElement {
    let ticket = if at.still { None } else { at.shared.drawn.borrow().menus.ticket(made, &at.row, at.menu_cell.as_ref()) };
    let (id, binding) = match ticket {
        Some((number, binding)) => (SharedString::from(format!("plugin-menu:{number}:{id}")), Some(binding)),
        None => (id, None),
    };
    let (current, within) = (binding.clone(), at.clone());
    let mut button = MenuButton::new(id.clone(), move |_, cx| {
        current.as_ref().and_then(Weak::upgrade).map(|menu| spec(&menu, &within, cx)).unwrap_or_default()
    }).name(made.name.clone()).label(made.label.clone()).size(convert::size(made.size));
    if let Some(source) = &made.icon {
        button = button.icon(convert::icon(source, at));
    }
    match binding {
        Some(binding) => Bound { id, button, at: at.clone(), binding }.into_any_element(),
        None => button.into_any_element(),
    }
}

#[derive(IntoElement)]
struct Bound {
    id: SharedString,
    button: MenuButton,
    at: At,
    binding: Weak<view::Menu>,
}

impl RenderOnce for Bound {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, button, at, binding } = self;
        let mount = window.use_keyed_state((ElementId::from(id), "mounted-menu"), cx, |_, _| ()).downgrade();
        button.on_choice(move |MenuPicked(picked, checked), _, _| {
            if mount.upgrade().is_some()
                && let Some(made) = binding.upgrade()
                && let Some(item) = enabled(&made.groups, &picked)
                && !item.on.is_empty() && item.checked.is_some() == checked.is_some()
            {
                at.act(&item.on, checked.map(Value::Bool));
            }
        })
    }
}
