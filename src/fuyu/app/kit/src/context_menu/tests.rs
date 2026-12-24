use gpui::{Modifiers, TestAppContext, VisualTestContext, point, px};

use super::*;
use crate::testing::{Log, Seen, show};

fn spec(search: bool) -> MenuSpec {
    let sizes = vec![MenuGroup::new(vec![MenuItem::new("small", "小"), MenuItem::new("large", "大")])];
    let groups = vec![
        MenuGroup::new(vec![MenuItem::new("copy", "复制").shortcut("Ctrl+Shift+C"), MenuItem::new("paste", "粘贴").disabled(true), MenuItem::new("size", "预览大小").inside(sizes)]),
        MenuGroup::titled("显示", vec![MenuItem::new("time", "时间").checked(true).stays(), MenuItem::new("delete", "删除").danger()]),
    ];
    MenuSpec { search, ..MenuSpec::new("条目", groups) }
}

fn opened(cx: &mut TestAppContext, search: bool) -> (Log<SharedString>, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let (one, two) = (given.clone(), given.clone());
        div()
            .child(ContextMenu::new("row", move |_, _| spec(search), Button::new("target", "一行").on_press(|_, _| {})).on_pick(move |id, _, _| one.add(id)))
            .child(MenuButton::new("more", |_, _| MenuSpec::new("更多", vec![MenuGroup::new(vec![MenuItem::new("clear", "全部清空")])])).on_pick(move |id, _, _| two.add(id)))
    });
    (log, cx)
}

fn right_click(cx: &mut VisualTestContext) {
    let at = point(px(20.0), px(12.0));
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
}

#[gpui::test]
fn a_right_click_opens_it_and_a_click_picks(cx: &mut TestAppContext) {
    let (log, cx) = opened(cx, false);
    assert!(cx.node(Role::Menu, "条目").is_none());
    right_click(cx);
    cx.need(Role::Menu, "条目");
    assert!(cx.need(Role::MenuItem, "粘贴").is_disabled());
    cx.press(Role::MenuItem, "复制");
    assert_eq!(log.take(), ["copy"]);
    assert!(cx.node(Role::Menu, "条目").is_none());
}

#[gpui::test]
fn the_keyboard_opens_walks_and_gives_the_focus_back(cx: &mut TestAppContext) {
    let (log, cx) = opened(cx, false);
    cx.keys("tab shift-f10 down enter");
    cx.need(Role::Button, "返回 预览大小");
    cx.keys("down enter");
    assert_eq!(log.take(), ["large"]);
    cx.keys("shift-f10 down right left");
    cx.need(Role::MenuItem, "复制");
    cx.keys("escape");
    assert!(cx.node(Role::Menu, "条目").is_none());
    cx.keys("shift-f10 enter");
    assert_eq!(log.take(), ["copy"]);
}

#[gpui::test]
fn a_tick_stays_open_and_a_shortcut_needs_no_menu(cx: &mut TestAppContext) {
    let (log, cx) = opened(cx, false);
    right_click(cx);
    cx.press(Role::MenuItemCheckBox, "时间");
    assert_eq!(cx.need(Role::MenuItemCheckBox, "时间").is_selected(), Some(false));
    assert_eq!(log.take(), ["time"]);
    cx.keys("escape ctrl-shift-c");
    assert_eq!(log.take(), ["copy"]);
}

#[gpui::test]
fn searching_looks_into_the_pages(cx: &mut TestAppContext) {
    let (log, cx) = opened(cx, true);
    right_click(cx);
    cx.simulate_input("大");
    cx.need(Role::MenuItem, "预览大小");
    cx.keys("down enter");
    assert_eq!(log.take(), ["large"]);
}

#[gpui::test]
fn the_more_button_opens_and_shuts_it(cx: &mut TestAppContext) {
    let (log, cx) = opened(cx, false);
    cx.press(Role::Button, "更多");
    cx.need(Role::Menu, "更多");
    cx.wait(1000);
    cx.press(Role::Button, "更多");
    assert!(cx.node(Role::Menu, "更多").is_none());
    cx.wait(1000);
    cx.press(Role::Button, "更多");
    cx.press(Role::MenuItem, "全部清空");
    assert_eq!(log.take(), ["clear"]);
}

#[gpui::test]
fn in_high_contrast_the_row_in_hand_has_an_edge(cx: &mut TestAppContext) {
    let theme = crate::testing::strong();
    let (_, cx) = crate::testing::show_as(cx, &theme, |_, _| ContextMenu::new("row", |_, _| spec(false), Button::new("target", "一行").on_press(|_, _| {})));
    cx.keys("tab shift-f10");
    assert_eq!(cx.edges(Role::MenuItem, "复制"), [Theme::new(&theme).colors.edge_on]);
    assert!(cx.edges(Role::MenuItem, "预览大小").is_empty());
}

