use app_kit::{Size, button::Button, context_menu::{ContextMenu, MenuButton, MenuGroup, MenuItem, MenuSpec}, stack::Stack};
use gpui::{App, IntoElement, ParentElement, SharedString, Styled, Window, div, px};

use super::{State, say, state};

fn spec(cx: &App, search: bool) -> MenuSpec {
    let item = |id: &'static str, zh: &'static str, en: &'static str| MenuItem::new(id, say(cx, zh, en));
    let sizes = vec![MenuGroup::new(vec![item("small", "小", "Small").checked(true), item("large", "大", "Large").checked(false)])];
    let groups = vec![
        MenuGroup::new(vec![
            item("paste", "粘贴为纯文字", "Paste as plain text").icon("clipboard-type").shortcut("Ctrl+Shift+V").limit_shortcut_to_page(),
            item("open", "打开链接", "Open link").icon("external-link").disabled(true).hint(say(cx, "这一条里没有链接", "There is no link in this entry")),
            item("size", "预览大小", "Preview size").icon("scaling").inside(sizes),
        ]),
        MenuGroup::titled(say(cx, "显示", "Show"), vec![item("from", "从哪个应用复制的", "The app it came from").checked(true).stays(), item("time", "多久以前", "How long ago").checked(false).stays()]),
        MenuGroup::new(vec![item("delete", "删除", "Delete").icon("trash-2").shortcut("Delete").danger()]),
    ];
    let made = MenuSpec::new(say(cx, "条目", "Entry"), groups);
    if search { made.search() } else { made }
}

pub fn rows(_: &[SharedString], _: &mut Window, cx: &mut App) -> MenuSpec {
    spec(cx, false)
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let words: SharedString = say(cx, "右键点我", "Right-click me");
    vec![state("more button, right click", move |_, _| {
        div().h(px(360.0)).child(Stack::new("row").across().gap(Size::S).children([
            ContextMenu::new("line", |_, cx| spec(cx, false), Button::new("line", words.clone())).into_any_element(),
            MenuButton::new("more", |_, cx| spec(cx, false)).into_any_element(),
            MenuButton::new("panel", |_, cx| spec(cx, true)).icon("search").into_any_element(),
        ]))
    })]
}
