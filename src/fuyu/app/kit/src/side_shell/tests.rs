use std::{cell::RefCell, rc::Rc};

use gpui::{AppContext, TestAppContext};

use super::*;
use crate::testing::{Log, Seen, show};

#[gpui::test]
fn the_sidebar_hides_and_a_hidden_one_opens_on_the_side_it_moves_to(cx: &mut TestAppContext) {
    let log = Log::default();
    let heard = log.clone();
    let sides = cx.update(|cx| {
        let sides = cx.new(|cx| Sides::new(true, false, cx));
        cx.subscribe(&sides, move |_, now: &SidesChanged, _| heard.add((now.open, now.on_right))).detach();
        sides
    });
    let given = sides.clone();
    let drawn = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&drawn);
    let cx = show(cx, move |_, _| {
        let seen = Rc::clone(&seen);
        SideShell::new(&given, Ground::SoftDark).sidebar("页面", move |on_right, _, _| {
            seen.borrow_mut().push(on_right);
            div()
        })
    });
    assert_eq!(cx.need(Role::Button, "收起侧栏").is_expanded(), Some(true));
    cx.press(Role::Button, "收起侧栏");
    cx.wait(1000);
    assert_eq!(cx.need(Role::Button, "展开侧栏").is_expanded(), Some(false));
    drawn.borrow_mut().clear();
    cx.update(|_, cx| sides.update(cx, |sides, cx| sides.put(true, cx)));
    cx.wait(1000);
    cx.redraw();
    assert_eq!(drawn.borrow().iter().find(|on_right| !**on_right), None);
    assert!(!drawn.borrow().is_empty());
    assert_eq!(log.take(), [(false, false), (true, true)]);
}
