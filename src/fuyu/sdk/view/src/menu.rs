use serde::{Deserialize, Serialize};

use crate::base::{Action, Size, is_default};
use crate::look::IconSource;

/// 菜单里的一项。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MenuItem {
    /// 在整个菜单里（子页也算）不能重复。
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconSource>,
    /// 字下面的一行小字。
    #[serde(default, skip_serializing_if = "is_default")]
    pub hint: String,
    /// 快捷键，例如 `Delete`、`Ctrl+D`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub shortcut: String,
    /// 填了就是能勾的项，值是现在勾没勾。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    /// 点了菜单不关。
    #[serde(default, skip_serializing_if = "is_default")]
    pub stays: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub danger: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub disabled: bool,
    /// 只用在列表的行菜单里：点了就地改这一行的名字，改完走列表的 `on_rename`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub renames: bool,
    /// 有东西就是进子页的项。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inside: Vec<MenuGroup>,
    /// 点这一项。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on: Action,
}

impl MenuItem {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(MenuItem { with_id => id: String });

/// 菜单里的一组项，组和组之间有分隔线。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MenuGroup {
    #[serde(default, skip_serializing_if = "is_default")]
    pub title: String,
    pub items: Vec<MenuItem>,
}

impl MenuGroup {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(MenuGroup { with_title => title: String, with_items => items: Vec<MenuItem> });

/// 一个菜单。单独放在树里是一个「更多」按钮，放在列表行上是这一行的右键菜单。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Menu {
    /// 读屏名字，空着用现成的「更多」。
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: String,
    pub groups: Vec<MenuGroup>,
    /// 菜单里带搜索框。
    #[serde(default, skip_serializing_if = "is_default")]
    pub search: bool,
    /// 按钮上的字，空着只画图标。行菜单不看。
    #[serde(default, skip_serializing_if = "is_default")]
    pub label: String,
    /// 按钮的图标，空着是三个点。行菜单不看。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconSource>,
    /// 按钮的大小。行菜单不看。
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: Size,
}

impl Menu {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Menu { with_name => name: String, with_groups => groups: Vec<MenuGroup> });

/// 一个菜单，里面先放一组没有标题的项。
pub fn menu(name: impl Into<String>, items: impl IntoIterator<Item = MenuItem>) -> Menu {
    Menu { name: name.into(), ..Menu::default() }.group("", items)
}

/// 菜单里的一项。
pub fn menu_item(id: impl Into<String>, label: impl Into<String>) -> MenuItem {
    MenuItem { id: id.into(), label: label.into(), ..MenuItem::default() }
}

fn grouped(groups: &mut Vec<MenuGroup>, title: String, items: impl IntoIterator<Item = MenuItem>) {
    let items: Vec<MenuItem> = items.into_iter().collect();
    if !items.is_empty() {
        groups.push(MenuGroup { title, items });
    }
}

fn find<'a>(groups: &'a [MenuGroup], wanted: &dyn Fn(&MenuItem) -> bool) -> Option<&'a MenuItem> {
    groups.iter().flat_map(|group| &group.items).find_map(|item| if wanted(item) { Some(item) } else { find(&item.inside, wanted) })
}

impl Menu {
    /// 再加一组。
    pub fn group(mut self, title: impl Into<String>, items: impl IntoIterator<Item = MenuItem>) -> Self {
        grouped(&mut self.groups, title.into(), items);
        self
    }

    pub fn search(mut self) -> Self {
        self.search = true;
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// 按钮上的内置图标。
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(IconSource::Name(name.into()));
        self
    }

    /// 按钮上的图标。
    pub fn icon_of(mut self, source: IconSource) -> Self {
        self.icon = Some(source);
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// 找第一个符合条件的项，子页里的也找。
    pub fn find(&self, wanted: impl Fn(&MenuItem) -> bool) -> Option<&MenuItem> {
        find(&self.groups, &wanted)
    }
}

impl MenuItem {
    pub fn on<T: Serialize>(mut self, act: T) -> Self {
        self.on = Action::of(&act);
        self
    }

    /// 这一项前面的内置图标。
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(IconSource::Name(name.into()));
        self
    }

    /// 这一项前面的图标。
    pub fn icon_of(mut self, source: IconSource) -> Self {
        self.icon = Some(source);
        self
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    pub fn shortcut(mut self, keys: impl Into<String>) -> Self {
        self.shortcut = keys.into();
        self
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

    pub fn renames(mut self) -> Self {
        self.renames = true;
        self
    }

    /// 给子页加一组。
    pub fn inside(mut self, title: impl Into<String>, items: impl IntoIterator<Item = MenuItem>) -> Self {
        grouped(&mut self.inside, title.into(), items);
        self
    }
}
