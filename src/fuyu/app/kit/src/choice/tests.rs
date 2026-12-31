use std::{cell::RefCell, rc::Rc};

use gpui::{TestAppContext, VisualTestContext};

use super::*;
use crate::testing::{Seen, show};

fn three() -> Vec<Opt> {
    vec![Opt::new("a", "甲"), Opt::new("b", "乙").hint("第二个"), Opt::new("c", "丙")]
}

fn choice<'a>(cx: &'a mut TestAppContext, start: &[&'static str], multiple: bool, cards: bool) -> (Rc<RefCell<Picks>>, &'a mut VisualTestContext) {
    let picked = Rc::new(RefCell::new(start.iter().map(|id| SharedString::from(*id)).collect::<Vec<_>>()));
    let given = Rc::clone(&picked);
    let cx = show(cx, move |_, _| {
        let picked = Rc::clone(&given);
        let now = picked.borrow().clone();
        Choice::new("which", "选哪个", three()).picked(now).multiple(multiple).cards(cards).on_pick(move |picks, window, _| {
            *picked.borrow_mut() = picks;
            window.refresh();
        })
    });
    (picked, cx)
}

#[test]
fn picks_keep_the_order_of_the_options() {
    let picks = |picked: &[&'static str], at, multiple| after_pick(&three(), &picked.iter().map(|id| SharedString::from(*id)).collect::<Vec<_>>(), at, multiple);
    assert_eq!(picks(&["c"], 0, true).unwrap(), ["a", "c"]);
    assert_eq!(picks(&["a", "c"], 0, true).unwrap(), ["c"]);
    assert_eq!(picks(&["a"], 0, false), None);
    assert_eq!(picks(&["a"], 2, false).unwrap(), ["c"]);
    assert_eq!(picks(&[], 9, false), None);
}

#[gpui::test]
fn one_of_several_follows_the_arrows_and_the_digits(cx: &mut TestAppContext) {
    let (picked, cx) = choice(cx, &["a"], false, false);
    cx.need(Role::RadioGroup, "选哪个");
    cx.keys("tab right");
    assert_eq!(*picked.borrow(), ["b"]);
    cx.keys("3");
    assert_eq!(*picked.borrow(), ["c"]);
    cx.keys("right");
    assert_eq!(*picked.borrow(), ["a"]);
    cx.press(Role::RadioButton, "乙");
    assert_eq!(*picked.borrow(), ["b"]);
    assert_eq!(cx.need(Role::RadioButton, "乙").toggled(), Some(Toggled::True));
}

#[gpui::test]
fn several_are_ticked_one_by_one(cx: &mut TestAppContext) {
    let (picked, cx) = choice(cx, &[], true, true);
    cx.keys("tab space down down space");
    assert_eq!(*picked.borrow(), ["a", "c"]);
    cx.press(Role::CheckBox, "甲");
    assert_eq!(*picked.borrow(), ["c"]);
}

#[gpui::test]
fn in_high_contrast_the_picked_one_has_an_edge(cx: &mut TestAppContext) {
    for cards in [false, true] {
        let spec = crate::testing::strong();
        let (_, cx) = crate::testing::show_as(cx, &spec, move |_, _| Choice::new("pick", "挑", [Opt::new("a", "甲"), Opt::new("b", "乙")]).cards(cards).picked(["b"]));
        assert_eq!(cx.edges(Role::RadioButton, "乙"), [Theme::new(&spec).colors.edge_on]);
        assert!(cx.edges(Role::RadioButton, "甲").is_empty());
    }
}

#[gpui::test]
fn a_blocked_one_says_so(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Choice::new("pick", "挑", [Opt::new("a", "甲")]).disabled(true));
    assert!(cx.need(Role::RadioGroup, "挑").is_disabled());
    assert!(cx.need(Role::RadioButton, "甲").is_disabled());
}

#[gpui::test]
fn choices_under_a_focused_page_do_not_claim_its_focus(cx: &mut TestAppContext) {
    let page = cx.update(|cx| cx.focus_handle());
    let given = page.clone();
    let cx = show(cx, move |_, _| {
        div()
            .id("page")
            .role(Role::Group)
            .track_focus(&given)
            .child(Choice::new("first", "第一组", three()).picked(["a"]))
            .child(Choice::new("second", "第二组", three()).picked(["b"]))
    });
    cx.update(|window, cx| window.focus(&page, cx));
    cx.redraw();
    cx.need(Role::RadioGroup, "第二组");
}
