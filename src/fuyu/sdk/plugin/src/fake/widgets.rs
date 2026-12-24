use fuyu_api::{Surface, UserAct};
use fuyu_view::{Action, List, Menu, MenuItem, Node, ROWS_PER_ASK, Row, Toast};
use serde_json::{Value, json};

use super::Fake;
use super::find::{Found, walk};
use crate::Plugin;

fn entry<'a>(menu: &'a Menu, label: &str) -> Option<&'a MenuItem> {
    menu.find(|item| item.label == label && item.inside.is_empty())
}

fn pickable(item: &MenuItem) {
    assert!(!item.disabled, "菜单项 {} 现在点不了", item.label);
}

impl<P: Plugin> Fake<P> {
    pub(super) fn nodes<T>(&mut self, surface: &Surface, pick: impl Fn(&Node) -> Option<T>) -> Vec<T> {
        let tree = self.render(surface);
        let mut found = Vec::new();
        walk(&tree, None, &mut |one| {
            if let Found::Other(node) = one {
                found.extend(pick(node));
            }
        });
        found
    }

    /// 在菜单按钮里挑一项：按菜单的读屏名字或按钮上的字找菜单，按项的字找项，子页里的也算。
    /// 能勾的项和主程序一样把点了以后该是什么放进 `cx.value()`。
    pub fn pick(&mut self, surface: &Surface, menu: &str, item: &str) {
        let menus = self.nodes(surface, |node| if let Node::Menu(made) = node { Some((**made).clone()) } else { None });
        let found = menus.iter().find(|made| made.name == menu || made.label == menu).unwrap_or_else(|| panic!("没有菜单 {menu}"));
        let found = entry(found, item).unwrap_or_else(|| panic!("菜单 {menu} 里没有 {item}"));
        pickable(found);
        let value = found.checked.map(|checked| Value::Bool(!checked));
        self.send_action(surface, found.on.clone(), None, None, value);
    }

    pub(super) fn list_at(&mut self, surface: &Surface, list: &str) -> List {
        let lists = self.nodes(surface, |node| if let Node::List(made) = node { Some((**made).clone()) } else { None });
        lists.into_iter().find(|one| one.id == list).unwrap_or_else(|| panic!("没有列表 {list}"))
    }

    pub(super) fn listed(&mut self, surface: &Surface, list: &str, row: &str) -> Row {
        let total = self.list_at(surface, list).total;
        let mut from = 0;
        while from < total {
            if let Some(found) = self.rows(surface, list, from, from + ROWS_PER_ASK).into_iter().find(|one| one.id == row) {
                return found;
            }
            from += ROWS_PER_ASK;
        }
        panic!("列表 {list} 里没有行 {row}");
    }

    /// 在列表的行菜单里挑一项。`rows` 是选中的几行，按列表里的顺序写；只右键一行就写那一行。
    /// 弹的是排在最前面、挂了菜单的那一行的菜单。带 `renames` 的项用 [`Fake::rename`]。
    pub fn pick_row(&mut self, surface: &Surface, list: &str, rows: &[&str], item: &str) {
        let menu = rows.iter().find_map(|row| self.listed(surface, list, row).menu);
        let menu = menu.unwrap_or_else(|| panic!("这几行没有菜单：{rows:?}"));
        let found = entry(&menu, item).unwrap_or_else(|| panic!("行菜单里没有 {item}"));
        pickable(found);
        assert!(!found.renames, "{item} 是就地改名，用 Fake::rename");
        self.send_action(surface, found.on.clone(), Some(list), rows.first().copied(), Some(json!(rows)));
    }

    /// 就地改一行的名字。列表没开 `renames` 会 panic。
    pub fn rename(&mut self, surface: &Surface, list: &str, row: &str, name: &str) {
        let made = self.list_at(surface, list);
        assert!(!made.on_rename.is_empty(), "列表 {list} 不能改名");
        self.listed(surface, list, row);
        self.send_action(surface, made.on_rename, Some(list), Some(row), Some(name.into()));
    }

    /// 按住（`true`）或松开（`false`）空格看一行。
    pub fn peek(&mut self, surface: &Surface, list: &str, row: &str, on: bool) {
        let made = self.list_at(surface, list);
        assert!(!made.on_peek.is_empty(), "列表 {list} 不能按住空格看");
        self.listed(surface, list, row);
        self.send_action(surface, made.on_peek, Some(list), Some(row), Some(on.into()));
    }

    /// 点一张图片，按它的读屏名字找。
    pub fn press_image(&mut self, surface: &Surface, name: &str) {
        let images = self.nodes(surface, |node| if let Node::Image(made) = node { Some(made.clone()) } else { None });
        let found = images.into_iter().find(|made| made.name == name).unwrap_or_else(|| panic!("没有图片 {name}"));
        self.send_action(surface, found.on, None, None, None);
    }

    /// 这一页上现在的一条提示条。
    pub fn toast(&mut self, surface: &Surface, id: &str) -> Option<Toast> {
        let toasts = self.nodes(surface, |node| if let Node::Toast(made) = node { Some((**made).clone()) } else { None });
        toasts.into_iter().find(|one| one.id == id)
    }

    /// 点提示条上的撤销。
    pub fn undo(&mut self, surface: &Surface, id: &str) {
        let toast = self.toast(surface, id).unwrap_or_else(|| panic!("没有提示条 {id}"));
        assert!(!toast.on_undo.is_empty(), "提示条 {id} 没有撤销");
        self.send_action(surface, toast.on_undo, None, None, Some(id.into()));
    }

    /// 提示条自己走了，或者用户关掉了。
    pub fn expire(&mut self, surface: &Surface, id: &str) {
        let toast = self.toast(surface, id).unwrap_or_else(|| panic!("没有提示条 {id}"));
        self.send_action(surface, toast.on_gone, None, None, Some(id.into()));
    }

    /// 看图框转到了顺时针第几个直角（0 到 3），按它的读屏名字找。
    pub fn turn(&mut self, surface: &Surface, name: &str, quarters: u8) {
        let viewers = self.nodes(surface, |node| if let Node::Viewer(made) = node { Some((**made).clone()) } else { None });
        let found = viewers.into_iter().find(|made| made.name == name).unwrap_or_else(|| panic!("没有看图框 {name}"));
        self.send_action(surface, found.on_turn, None, None, Some(quarters.into()));
    }

    /// 表单里的快捷键行开始（`true`）或结束（`false`）录键。录到的键用 [`Fake::fill`] 交。
    pub fn listening(&mut self, surface: &Surface, row: &str, on: bool) {
        let forms = self.nodes(surface, |node| if let Node::Form(made) = node { Some(made.clone()) } else { None });
        let has = |made: &fuyu_view::Form| made.sections.iter().flat_map(|section| &section.rows).any(|field| field.key == row);
        let found = forms.into_iter().find(has).unwrap_or_else(|| panic!("表单里没有 {row}"));
        self.send_action(surface, found.listening, None, Some(row), Some(on.into()));
    }

    pub(super) fn send_action(&mut self, surface: &Surface, action: Action, list: Option<&str>, row: Option<&str>, value: Option<Value>) {
        if !action.is_empty() {
            self.act(surface, UserAct { action, list: list.map(str::to_owned), row: row.map(str::to_owned), value });
        }
    }
}
