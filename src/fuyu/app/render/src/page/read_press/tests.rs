use std::{cell::RefCell, rc::Rc};

use app_kit::{Spec, Theme, install};
use fuyu_api::Edit;
use fuyu_view::{Action, Button, Node, button, column, input, text};
use gpui::{AppContext, TestAppContext};
use serde_json::json;

use crate::{Event, Page, at::At};

fn form(save: Button) -> Node {
    column([Node::from(input("title", "标题").on("typed")), save.into()]).into()
}

fn take_press(page: &Page) -> impl Fn() + use<> {
    let Node::Stack(stack) = page.tree.as_deref().unwrap() else { panic!("正文") };
    let Node::Button(button) = &stack.children[1] else { panic!("按钮") };
    At::top(&page.shared).read_press(button, &"save".into()).unwrap().1
}

#[gpui::test]
fn a_taken_callback_cannot_deliver_another_input_after_reading_is_revoked(cx: &mut TestAppContext) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let (_, cx) = cx.add_window_view(|_, _| Page::new(|_| {}));
    for seal in ["", "draft"] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let sent = events.clone();
        cx.update(|window, cx| {
            let view = cx.new(|_| Page::new(move |event| sent.borrow_mut().push(event)).unread());
            view.update(cx, |page, cx| {
                let save = button("允许").after_reading().on("saved").seals(seal);
                page.set(form(save.clone()), window, cx);
                let unread = take_press(page);
                page.set_read(true, cx);
                let first = take_press(page);
                assert!(page.edit("title", Edit::Insert("草稿".into()), window, cx));
                page.set_read(false, cx);
                first();
                assert!(events.borrow().is_empty());
                page.set_read(true, cx);
                let fresh = take_press(page);
                first();
                unread();
                assert!(events.borrow().is_empty());
                page.set_read(true, cx);
                page.set(form(save), window, cx);
                fresh();
                let events = events.take();
                let [Event::Act(edit), saved] = events.as_slice() else { panic!("{events:?}") };
                assert_eq!(edit.action, Action::of(&"typed"));
                assert_eq!(edit.value, Some(json!("草稿")));
                let act = match saved {
                    Event::Act(act) if seal.is_empty() => act,
                    Event::Press { act, seal: sent } if !seal.is_empty() && sent == seal => act,
                    _ => panic!("{events:?}"),
                };
                assert_eq!(act.action, Action::of(&"saved"));
            });
        });
    }
}

#[gpui::test]
fn returning_to_the_same_declaration_does_not_restore_a_taken_callback(cx: &mut TestAppContext) {
    let events = Rc::new(RefCell::new(Vec::new()));
    let sent = events.clone();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let (view, cx) = cx.add_window_view(|_, _| Page::new(move |event| sent.borrow_mut().push(event)));
    cx.update(|window, cx| view.update(cx, |page, cx| {
        let original = || button("允许").after_reading().on("saved");
        page.set(form(original()), window, cx);
        for change in [
            form(original().on("other")), form(original().seals("other")), form(original().busy(true)),
            form(original().disabled(true)), form(original().confirm("再点一次")), form(button("允许").on("saved")),
            text("已撤掉").into(),
        ] {
            let press = take_press(page);
            page.set(change, window, cx);
            page.set(form(original()), window, cx);
            press();
            assert!(events.borrow().is_empty());
        }
        take_press(page)();
        assert!(matches!(events.take().as_slice(), [Event::Act(act)] if act.action == Action::of(&"saved")));
    }));
}
