use gpui::{Keystroke, Modifiers, SharedString};

use crate::{icon::IconSource, shortcut};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuShortcut {
    keys: SharedString,
    page_only: bool,
}

impl<T: Into<SharedString>> From<T> for MenuShortcut {
    fn from(keys: T) -> Self {
        Self { keys: keys.into(), page_only: false }
    }
}

impl std::ops::Deref for MenuShortcut {
    type Target = SharedString;

    fn deref(&self) -> &Self::Target {
        &self.keys
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuItem {
    pub id: SharedString,
    pub label: SharedString,
    pub hint: SharedString,
    pub note: SharedString,
    pub icon: Option<IconSource>,
    pub shortcut: MenuShortcut,
    pub checked: Option<bool>,
    pub stays: bool,
    pub danger: bool,
    pub disabled: bool,
    pub inside: Vec<MenuGroup>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuGroup {
    pub title: SharedString,
    pub items: Vec<MenuItem>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuSpec {
    pub name: SharedString,
    pub groups: Vec<MenuGroup>,
    pub search: bool,
}

pub(super) enum Binding<'a> {
    Miss,
    Blocked,
    Hit(&'a MenuItem),
}

fn visit<'a>(groups: &'a [MenuGroup], disabled: bool, see: &mut impl FnMut(&'a MenuItem, bool)) {
    for item in groups.iter().flat_map(|group| &group.items) {
        let disabled = disabled || item.disabled;
        see(item, disabled);
        if !item.inside.is_empty() {
            visit(&item.inside, disabled, see);
        }
    }
}

impl MenuItem {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self { id: id.into(), label: label.into(), ..Self::default() }
    }

    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = hint.into();
        self
    }

    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = note.into();
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut.keys = shortcut.into();
        self
    }

    pub fn limit_shortcut_to_page(mut self) -> Self {
        self.shortcut.page_only = true;
        self
    }

    pub(super) fn page_shortcut(&self) -> bool {
        self.danger || self.shortcut.page_only
    }

    pub(super) fn matches_query(&self, query: &str) -> bool {
        let query = query.trim();
        query.is_empty() || fits(self, &query.to_lowercase())
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    pub fn stays(mut self) -> Self {
        self.stays = true;
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn inside(mut self, groups: Vec<MenuGroup>) -> Self {
        self.inside = groups;
        self
    }

    pub(super) fn keys(&self) -> SharedString {
        shortcut::Keys::in_window(&self.shortcut).shown()
    }
}

impl MenuGroup {
    pub fn new(items: Vec<MenuItem>) -> Self {
        Self { title: SharedString::default(), items }
    }

    pub fn titled(title: impl Into<SharedString>, items: Vec<MenuItem>) -> Self {
        Self { title: title.into(), items }
    }
}

impl MenuSpec {
    pub fn new(name: impl Into<SharedString>, groups: Vec<MenuGroup>) -> Self {
        Self { name: name.into(), groups, search: false }
    }

    pub fn search(mut self) -> Self {
        self.search = true;
        self
    }

    pub fn meant(&self, pressed: &Keystroke) -> Option<SharedString> {
        self.meant_on(pressed, cfg!(target_os = "macos"))
    }

    pub(super) fn meant_on(&self, pressed: &Keystroke, mac: bool) -> Option<SharedString> {
        match self.binding(pressed, mac, &self.groups) {
            Binding::Hit(item) => Some(item.id.clone()),
            _ => None,
        }
    }

    pub(super) fn reserve_page_keys(&self, keys: &mut Vec<Keystroke>) {
        visit(&self.groups, false, &mut |item, _| {
            if item.shortcut.page_only && item.inside.is_empty()
                && let Some(key) = shortcut::read(&item.shortcut)
                && !keys.iter().any(|old| shortcut::same(old, &key))
            {
                keys.push(key);
            }
        });
    }

    pub(super) fn binding(&self, pressed: &Keystroke, mac: bool, page: &[MenuGroup]) -> Binding<'_> {
        let bound = self.bound(pressed, page);
        if matches!(bound, Binding::Miss) && mac && pressed.key == "backspace" && pressed.modifiers == Modifiers::command() {
            return self.bound(&Keystroke { key: "delete".into(), ..Keystroke::default() }, page);
        }
        bound
    }

    fn bound(&self, pressed: &Keystroke, page: &[MenuGroup]) -> Binding<'_> {
        let mut matched = None;
        let mut conflict = false;
        let mut blocked = false;
        visit(&self.groups, false, &mut |item, disabled| {
            if !item.inside.is_empty() || item.shortcut.is_empty() || !shortcut::read(&item.shortcut).is_some_and(|keys| shortcut::same(&keys, pressed)) {
                return;
            }
            if disabled || item.page_shortcut() && !page.iter().flat_map(|group| &group.items).any(|row| std::ptr::eq(row, item)) {
                blocked = true;
            } else if matched.replace(item).is_some() {
                conflict = true;
            }
        });
        match matched {
            Some(item) if !conflict && self.identifiable(item) && (!item.shortcut.page_only || !item.id.trim().is_empty()) => Binding::Hit(item),
            None if !blocked => Binding::Miss,
            _ => Binding::Blocked,
        }
    }

    pub(super) fn identifiable(&self, item: &MenuItem) -> bool {
        if item.danger && (item.id.trim().is_empty() || item.label.trim().is_empty()) {
            return false;
        }
        let mut count = 0;
        visit(&self.groups, false, &mut |other, _| count += usize::from(other.id == item.id));
        count == 1
    }

    pub(super) fn page(&self, path: &[SharedString]) -> Option<(&[MenuGroup], Option<&MenuItem>)> {
        let mut groups = self.groups.as_slice();
        let mut parent = None;
        for id in path {
            let item = branch(groups, id)?;
            groups = &item.inside;
            parent = Some(item);
        }
        Some((groups, parent))
    }
}

pub(super) fn branch<'a>(groups: &'a [MenuGroup], id: &SharedString) -> Option<&'a MenuItem> {
    let mut matches = groups.iter().flat_map(|group| &group.items).filter(|item| item.id == *id);
    let item = matches.next()?;
    (!item.disabled && !item.inside.is_empty() && matches.next().is_none()).then_some(item)
}

fn fits(item: &MenuItem, query: &str) -> bool {
    item.label.to_lowercase().contains(query) || item.hint.to_lowercase().contains(query)
}

pub(super) fn found(groups: &[MenuGroup], query: &str) -> Vec<(SharedString, MenuItem)> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return groups.iter().flat_map(|group| group.items.iter().map(|item| (group.title.clone(), item.clone()))).collect();
    }
    let mut made = Vec::new();
    for group in groups {
        for item in &group.items {
            if fits(item, &query) {
                made.push((group.title.clone(), item.clone()));
            }
            if !item.disabled && !item.inside.is_empty() {
                made.extend(found(&item.inside, &query).into_iter().map(|(_, one)| (item.label.clone(), one)));
            }
        }
    }
    made
}
