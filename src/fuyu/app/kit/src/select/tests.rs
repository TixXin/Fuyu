use std::{cell::RefCell, rc::Rc};

use gpui::{TestAppContext, VisualTestContext};

use super::*;
use crate::testing::{Seen, show};

fn tongues() -> Vec<Opt> {
    vec![Opt::new("auto", "自动"), Opt::new("zh", "中文").hint("Chinese"), Opt::new("en", "English"), Opt::new("ja", "日本語").hint("Japanese"), Opt::new("es", "Español")]
}

fn select(cx: &mut TestAppContext, search: bool) -> (Rc<RefCell<SharedString>>, &mut VisualTestContext) {
    let value = Rc::new(RefCell::new(SharedString::from("zh")));
    let given = Rc::clone(&value);
    let cx = show(cx, move |_, _| {
        let value = Rc::clone(&given);
        let now = value.borrow().clone();
        Select::new("tongue", "语言", tongues()).search(search).value(now).on_pick(move |id, window, _| {
            *value.borrow_mut() = id;
            window.refresh();
        })
    });
    (value, cx)
}

#[test]
fn a_search_looks_at_labels_first_and_hints_after() {
    let ids = |query| matching(&tongues(), query).into_iter().map(|opt| opt.id).collect::<Vec<_>>();
    assert_eq!(ids("ES"), ["es", "zh", "ja"].map(SharedString::from));
    assert_eq!(ids("中"), ["zh"].map(SharedString::from));
    assert_eq!(ids("  ").len(), 5);
    assert!(ids("zzz").is_empty());
}

#[gpui::test]
fn one_is_picked_with_the_mouse(cx: &mut TestAppContext) {
    let (value, cx) = select(cx, false);
    assert_eq!(cx.need(Role::ComboBox, "语言").value(), Some("中文"));
    cx.press(Role::ComboBox, "语言");
    assert_eq!(cx.need(Role::ComboBox, "语言").is_expanded(), Some(true));
    cx.press(Role::ListBoxOption, "English");
    assert_eq!(*value.borrow(), "en");
    assert!(cx.node(Role::ListBoxOption, "English").is_none());
}

#[gpui::test]
fn a_press_on_the_open_box_closes_it(cx: &mut TestAppContext) {
    let (value, cx) = select(cx, false);
    cx.press(Role::ComboBox, "语言");
    cx.need(Role::ListBoxOption, "English");
    cx.press(Role::ComboBox, "语言");
    assert!(cx.node(Role::ListBoxOption, "English").is_none());
    assert_eq!(*value.borrow(), "zh");
}

#[gpui::test]
fn one_is_picked_with_the_keyboard(cx: &mut TestAppContext) {
    let (value, cx) = select(cx, false);
    cx.keys("tab enter down enter");
    assert_eq!(*value.borrow(), "en");
    cx.keys("down end escape");
    assert_eq!(*value.borrow(), "en");
    cx.keys("enter home enter");
    assert_eq!(*value.borrow(), "auto");
    cx.keys("space e enter");
    assert_eq!(*value.borrow(), "en");
}

#[gpui::test]
fn typing_narrows_the_list(cx: &mut TestAppContext) {
    let (value, cx) = select(cx, true);
    cx.keys("tab enter");
    cx.simulate_input("japan");
    assert!(cx.node(Role::ListBoxOption, "English").is_none());
    cx.keys("enter");
    assert_eq!(*value.borrow(), "ja");
    cx.keys("enter");
    cx.simulate_input("nothing");
    cx.need(Role::Status, "没有匹配的");
    cx.keys("escape");
    assert!(cx.node(Role::Status, "没有匹配的").is_none());
    cx.keys("enter");
    cx.keys("down enter");
    assert_eq!(*value.borrow(), "es");
}

#[gpui::test]
fn a_paste_into_the_search_waits_for_the_clipboard(cx: &mut TestAppContext) {
    let (_, cx) = select(cx, true);
    let held = crate::testing::Log::default();
    let taken = held.clone();
    cx.update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("japan".into()));
        let take = move || {
            taken.add("held");
            Some(())
        };
        crate::hold_while_pasting(take, cx);
    });
    cx.press(Role::ComboBox, "语言");
    cx.dispatch_action(crate::editing::Paste);
    assert!(cx.node(Role::ListBoxOption, "English").is_none());
    cx.need(Role::ListBoxOption, "日本語");
    assert_eq!(held.take(), ["held"]);
}

#[gpui::test]
fn however_it_closes_the_focus_is_on_the_box_again(cx: &mut TestAppContext) {
    for search in [false, true] {
        let (_, cx) = select(cx, search);
        cx.press(Role::ComboBox, "语言");
        cx.press(Role::ComboBox, "语言");
        let on_box = cx.update(|window, cx| window.focused(cx));
        assert!(on_box.is_some());
        cx.press(Role::ComboBox, "语言");
        cx.keys("escape");
        assert_eq!(cx.update(|window, cx| window.focused(cx)), on_box, "escape");
        cx.press(Role::ComboBox, "语言");
        cx.simulate_click(gpui::point(gpui::px(340.0), gpui::px(390.0)), gpui::Modifiers::default());
        assert!(cx.node(Role::ListBoxOption, "English").is_none());
        assert_eq!(cx.update(|window, cx| window.focused(cx)), on_box, "a click outside");
        cx.press(Role::ComboBox, "语言");
        cx.press(Role::ListBoxOption, "English");
        assert_eq!(cx.update(|window, cx| window.focused(cx)), on_box, "a pick");
    }
}

#[gpui::test]
fn in_high_contrast_the_row_in_hand_has_an_edge(cx: &mut TestAppContext) {
    let spec = crate::testing::strong();
    let (_, cx) = crate::testing::show_as(cx, &spec, |_, _| Select::new("tongue", "语言", tongues()).value("zh"));
    cx.press(Role::ComboBox, "语言");
    assert_eq!(cx.edges(Role::ListBoxOption, "中文"), [Theme::new(&spec).colors.edge_on]);
    assert!(cx.edges(Role::ListBoxOption, "日本語").is_empty());
}

#[gpui::test]
fn a_blocked_one_says_so(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Select::new("tongue", "语言", tongues()).disabled(true));
    let node = cx.need(Role::ComboBox, "语言");
    assert!(node.is_disabled());
    assert_eq!(node.is_expanded(), Some(false));
}

#[gpui::test]
fn choosing_a_candidate_does_not_pick_or_close_a_select(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let cx = show(cx, |_, _| div());
    cx.update(|window, cx| {
        let state = cx.new(|cx| Opened {
            open: false, at: 0, target: Bounds::default(), handle: cx.focus_handle(),
            scroll: ScrollHandle::new(), search: None, _heard: None,
        });
        let hand = Hand { state, options: Rc::new(tongues()), shown: Rc::new(tongues()), value: "zh".into(), search: true, on_pick: None, on_query: None };
        hand.open(window, cx);
        let search = hand.state.read(cx).search.clone().unwrap();
        search.update(cx, |search, cx| search.replace_and_mark_text_in_range(None, "ni", None, window, cx));
        for key in ["up", "down", "enter", "escape"] {
            assert!(!hand.key(key, window, cx));
        }
        assert!(hand.state.read(cx).open);
    });
}
