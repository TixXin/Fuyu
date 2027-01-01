use std::{cell::RefCell, rc::Rc};

use gpui::{Modifiers, Role, TestAppContext, Toggled, VisualTestContext, point, px};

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
fn a_menu_without_room_below_moves_up_and_shows_every_item(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let given = given.clone();
        let items = || (0..9).map(|at| MenuItem::new(format!("{at}"), format!("第 {at} 项"))).collect();
        div().pt(px(150.0)).child(ContextMenu::new("row", move |_, _| MenuSpec::new("条目", vec![MenuGroup::new(items())]), Button::new("target", "一行").on_press(|_, _| {})).on_pick(move |id, _, _| given.add(id)))
    });
    cx.simulate_resize(gpui::size(px(360.0), px(320.0)));
    let at = point(px(20.0), px(162.0));
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    assert!(log.take().is_empty());
    let menu = cx.need(Role::Menu, "条目").bounds().expect("it has a place");
    let last = cx.need(Role::MenuItem, "第 8 项").bounds().expect("it has a place");
    assert!(menu.y0 >= 0.0 && last.y1 <= menu.y1, "{menu:?} {last:?}");
    cx.press(Role::MenuItem, "第 8 项");
    assert_eq!(log.take(), ["8"]);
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
    assert_eq!(cx.need(Role::MenuItemCheckBox, "时间").toggled(), Some(Toggled::False));
    assert_eq!(log.take(), ["time"]);
    cx.keys("escape secondary-shift-c");
    assert_eq!(log.take(), ["copy"]);
}

#[test]
fn a_shortcut_is_written_the_way_the_system_writes_it() {
    let mac = cfg!(target_os = "macos");
    let keys = |keys: &str| MenuItem::new("copy", "复制").shortcut(keys.to_owned()).keys();
    assert_eq!(keys("Ctrl+Shift+C"), if mac { "⇧⌘C" } else { "Ctrl+Shift+C" });
    assert_eq!(keys(&keys("Alt+Delete")), if mac { "⌥⌦" } else { "Alt+Delete" });
    assert_eq!(keys(""), "");
}

#[test]
fn only_on_a_mac_is_command_backspace_the_delete_key() {
    let menu = |items: Vec<MenuItem>| MenuSpec::new("条目", vec![MenuGroup::new(items)]);
    let gone = || MenuItem::new("gone", "删除").shortcut("Delete");
    let meant = |menu: &MenuSpec, name: &'static str, mac| menu.meant_on(&gpui::Keystroke::parse(name).expect("a key"), mac);
    let one = menu(vec![gone()]);
    assert_eq!(meant(&one, "cmd-backspace", true), Some("gone".into()));
    assert_eq!(meant(&one, "delete", true), Some("gone".into()));
    assert_eq!(meant(&one, "delete", false), Some("gone".into()));
    for (name, mac) in [("ctrl-backspace", false), ("cmd-backspace", false), ("ctrl-backspace", true), ("backspace", true), ("backspace", false), ("cmd-shift-backspace", true), ("alt-backspace", true)] {
        assert_eq!(meant(&one, name, mac), None, "{name} {mac}");
    }
    assert_eq!(meant(&menu(vec![gone().disabled(true)]), "cmd-backspace", true), None);
    if cfg!(target_os = "macos") {
        let both = menu(vec![gone(), MenuItem::new("wipe", "清掉").shortcut("Cmd+Backspace")]);
        assert_eq!(meant(&both, "cmd-backspace", true), Some("wipe".into()));
    }
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn on_a_mac_command_backspace_in_a_search_with_words_deletes_nothing(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let given = given.clone();
        let spec = |_: &mut Window, _: &mut gpui::App| MenuSpec::new("条目", vec![MenuGroup::new(vec![MenuItem::new("delete", "删除").shortcut("Delete")])]).search();
        ContextMenu::new("row", spec, Button::new("target", "一行").on_press(|_, _| {})).on_pick(move |id, _, _| given.add(id))
    });
    right_click(cx);
    cx.need(Role::Menu, "条目");
    cx.simulate_input("删");
    cx.keys("cmd-backspace");
    assert!(log.take().is_empty());
    cx.need(Role::Menu, "条目");
}

#[test]
fn a_disabled_parent_blocks_search_shortcuts_and_navigation() {
    let child = MenuItem::new("drop", "移除").shortcut("Delete");
    let inner = MenuItem::new("inner", "操作").inside(vec![MenuGroup::new(vec![child])]);
    let parent = MenuItem::new("parent", "高级").inside(vec![MenuGroup::new(vec![inner])]).disabled(true);
    let spec = MenuSpec::new("菜单", vec![MenuGroup::new(vec![parent])]).search();
    assert!(found(&spec.groups, "移除").is_empty());
    assert!(spec.page(&["parent".into()]).is_none());
    assert_eq!(spec.meant(&Keystroke::parse("delete").expect("a key")), None);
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
fn a_paste_into_the_search_waits_for_the_clipboard(cx: &mut TestAppContext) {
    let (_, cx) = opened(cx, true);
    let held = Log::default();
    let taken = held.clone();
    cx.update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("大".into()));
        let take = move || {
            taken.add("held");
            Some(())
        };
        crate::hold_while_pasting(take, cx);
    });
    right_click(cx);
    cx.dispatch_action(crate::editing::Paste);
    cx.need(Role::MenuItem, "预览大小");
    assert_eq!(held.take(), ["held"]);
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
fn however_it_closes_the_focus_goes_back(cx: &mut TestAppContext) {
    let away = point(px(340.0), px(390.0));
    for search in [false, true] {
        let (_, cx) = opened(cx, search);
        cx.keys("tab");
        let before = cx.update(|window, cx| window.focused(cx));
        cx.keys("shift-f10 escape");
        assert_eq!(cx.update(|window, cx| window.focused(cx)), before, "escape");
        cx.keys("shift-f10");
        cx.simulate_click(away, Modifiers::default());
        assert!(cx.node(Role::Menu, "条目").is_none());
        assert_eq!(cx.update(|window, cx| window.focused(cx)), before, "a click outside");
        right_click(cx);
        cx.press(Role::MenuItem, "复制");
        assert_eq!(cx.update(|window, cx| window.focused(cx)), before, "a pick");
    }
}

#[gpui::test]
fn a_click_on_another_button_moves_the_focus_there(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| {
        div()
            .child(ContextMenu::new("row", |_, _| spec(false), Button::new("target", "一行").on_press(|_, _| {})))
            .child(div().pt(px(320.0)).child(Button::new("other", "别的").on_press(|_, _| {})))
    });
    cx.keys("tab tab");
    let other = cx.update(|window, cx| window.focused(cx));
    right_click(cx);
    cx.need(Role::Menu, "条目");
    cx.press(Role::Button, "别的");
    assert!(cx.node(Role::Menu, "条目").is_none());
    assert_eq!(cx.update(|window, cx| window.focused(cx)), other);
}

#[gpui::test]
fn in_high_contrast_the_row_in_hand_has_an_edge(cx: &mut TestAppContext) {
    let theme = crate::testing::strong();
    let (_, cx) = crate::testing::show_as(cx, &theme, |_, _| ContextMenu::new("row", |_, _| spec(false), Button::new("target", "一行").on_press(|_, _| {})));
    cx.keys("tab shift-f10");
    assert_eq!(cx.edges(Role::MenuItem, "复制"), [Theme::new(&theme).colors.edge_on]);
    assert!(cx.edges(Role::MenuItem, "预览大小").is_empty());
}

type Opened = (gpui::FocusHandle, gpui::AnyElement);

fn menu_of_rows_gives_back(cx: &mut TestAppContext, draw: impl Fn(&mut Window, &mut gpui::App) -> Opened + 'static) {
    let kept: Rc<RefCell<Option<gpui::FocusHandle>>> = Rc::default();
    let given = Rc::clone(&kept);
    let cx = show(cx, move |window, cx| {
        let (handle, made) = draw(window, cx);
        given.replace(Some(handle));
        div().w(px(300.0)).h(px(200.0)).child(made)
    });
    cx.redraw();
    cx.redraw();
    let whole = kept.borrow().clone().expect("it was drawn");
    let ways: [fn(&mut VisualTestContext); 3] = [
        |cx| cx.keys("escape"),
        |cx| cx.simulate_click(point(px(340.0), px(390.0)), Modifiers::default()),
        |cx| cx.press(Role::MenuItem, "复制"),
    ];
    for close in ways {
        cx.simulate_mouse_down(point(px(30.0), px(20.0)), gpui::MouseButton::Right, Modifiers::default());
        cx.run_until_parked();
        cx.need(Role::Menu, "条目");
        close(cx);
        cx.run_until_parked();
        assert!(cx.node(Role::Menu, "条目").is_none());
        assert_eq!(cx.update(|window, cx| window.focused(cx)).as_ref(), Some(&whole));
    }
}

#[gpui::test]
fn the_menu_of_a_row_gives_the_focus_back_to_its_list(cx: &mut TestAppContext) {
    use crate::list::{List, ListSpec, Row, Ways};
    let kept: Rc<RefCell<Option<Entity<List>>>> = Rc::default();
    menu_of_rows_gives_back(cx, move |_, cx| {
        let list = kept.borrow_mut().get_or_insert_with(|| cx.new(|cx| {
            let mut list = List::new(ListSpec { name: "历史".into(), total: 1, ..ListSpec::default() }, cx);
            list.set_ways(Ways { menu: Some(Rc::new(|_, _, _| spec(false))), ..Ways::default() }, cx);
            list.put_rows(0, vec![Row { presses: true, ..Row::new("a", "一行") }], cx);
            list
        })).clone();
        (list.focus_handle(cx), list.into_any_element())
    });
}

#[gpui::test]
fn the_menu_of_a_cell_gives_the_focus_back_to_its_grid(cx: &mut TestAppContext) {
    use crate::{grid::{Grid, GridSpec}, list::{Row, Ways}};
    let kept: Rc<RefCell<Option<Entity<Grid>>>> = Rc::default();
    menu_of_rows_gives_back(cx, move |_, cx| {
        let grid = kept.borrow_mut().get_or_insert_with(|| cx.new(|cx| {
            let mut grid = Grid::new(GridSpec { name: "截图".into(), total: 1, ..GridSpec::default() }, cx);
            grid.set_ways(Ways { menu: Some(Rc::new(|_, _, _| spec(false))), ..Ways::default() }, cx);
            grid.put_rows(0, vec![Row { presses: true, ..Row::new("a", "一张") }], cx);
            grid
        })).clone();
        (grid.focus_handle(cx), grid.into_any_element())
    });
}

#[gpui::test]
fn the_menu_leaves_navigation_and_confirmation_to_the_ime(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let cx = show(cx, |_, _| div());
    cx.update(|window, cx| {
        let menu = cx.new(Menu::new);
        menu.update(cx, |menu, cx| menu.open(spec(true), Bounds::default(), window, cx));
        let search = menu.read(cx).open.as_ref().unwrap().search.clone().unwrap();
        search.update(cx, |search, cx| search.replace_and_mark_text_in_range(None, "ni", None, window, cx));
        assert_eq!(crate::input::editor_focus(window, cx), crate::input::EditorFocus::Composing);
        for key in ["up", "down", "enter", "escape", "ctrl-shift-c"] {
            let stroke = Keystroke::parse(key).unwrap();
            assert!(!menu.update(cx, |menu, cx| menu.key(&stroke, window, cx)));
        }
        assert!(menu.read(cx).is_open());
    });
}
