use std::{cell::RefCell, rc::Rc};

use gpui::{TestAppContext, VisualTestContext};

use super::*;
use crate::testing::{Seen, show};

fn tabs(cx: &mut TestAppContext, width: f32) -> (Rc<RefCell<SharedString>>, &mut VisualTestContext) {
    let active = Rc::new(RefCell::new(SharedString::from("one")));
    let given = Rc::clone(&active);
    let cx = show(cx, move |_, _| {
        let active = Rc::clone(&given);
        let now = active.borrow().clone();
        let items = [Tab::new("one", "倒计时").count(3), Tab::new("two", "秒表").dot(true), Tab::new("three", "世界时钟"), Tab::new("four", "番茄钟")];
        div().w(px(width)).child(Tabs::new("tabs", "计时", items, now).on_pick(move |id, window, _| {
            *active.borrow_mut() = id;
            window.refresh();
        }))
    });
    (active, cx)
}

#[test]
fn tabs_that_do_not_fit_go_away_but_never_the_active_one() {
    let widths = [50.0, 50.0, 50.0, 50.0];
    assert_eq!(fitting(&widths, 0, 206.0, 2.0, 30.0), [true; 4]);
    assert_eq!(fitting(&widths, 0, 140.0, 2.0, 30.0), [true, true, false, false]);
    assert_eq!(fitting(&widths, 3, 140.0, 2.0, 30.0), [true, false, false, true]);
    assert_eq!(fitting(&widths, 2, 10.0, 2.0, 30.0), [false, false, true, false]);
    assert!(fitting(&[], 0, 10.0, 2.0, 30.0).is_empty());
}

#[gpui::test]
fn arrows_walk_the_tabs(cx: &mut TestAppContext) {
    let (active, cx) = tabs(cx, 350.0);
    cx.need(Role::TabList, "计时");
    assert_eq!(cx.need(Role::Tab, "倒计时 3").is_selected(), Some(true));
    cx.keys("tab right");
    assert_eq!(*active.borrow(), "two");
    cx.keys("end");
    assert_eq!(*active.borrow(), "four");
    cx.press(Role::Tab, "世界时钟");
    assert_eq!(*active.borrow(), "three");
}

#[gpui::test]
fn tabs_without_room_wait_behind_a_menu(cx: &mut TestAppContext) {
    let (active, cx) = tabs(cx, 150.0);
    assert!(cx.node(Role::Tab, "番茄钟").is_none());
    cx.press(Role::ComboBox, "更多");
    cx.press(Role::ListBoxOption, "番茄钟");
    assert_eq!(*active.borrow(), "four");
    cx.need(Role::Tab, "番茄钟");
}

#[gpui::test]
fn in_high_contrast_the_open_tab_has_an_edge(cx: &mut TestAppContext) {
    for (spec, edges) in [(crate::Spec::default(), 0), (crate::testing::strong(), 1)] {
        let (_, cx) = crate::testing::show_as(cx, &spec, |_, _| Tabs::new("tabs", "页", [Tab::new("a", "甲"), Tab::new("b", "乙")], "a"));
        assert_eq!(cx.edges(Role::Tab, "甲"), vec![Theme::new(&spec).colors.edge_on; edges]);
        assert!(cx.edges(Role::Tab, "乙").is_empty());
    }
}
