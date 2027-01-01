use super::*;

#[gpui::test]
fn a_visible_hole_can_be_requested_again_after_a_rejected_reply(cx: &mut TestAppContext) {
    for grid in [false, true] {
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let requests = Rc::new(RefCell::new(Vec::new()));
        let log = requests.clone();
        let (view, cx) = cx.add_window_view(|_, _| Page::new(move |event| match event {
            Event::Rows { list, from, to } => {
                assert_eq!(list, "items");
                log.borrow_mut().push(from..to);
            }
            Event::Act(act) => panic!("{act:?}"),
            _ => {}
        }));
        cx.simulate_resize(size(px(460.0), px(450.0)));
        cx.update(|window, cx| view.update(cx, |page, cx| {
            start(page, grid, &[(0, "a"), (40, "b")], window, cx);
        }));
        cx.run_until_parked();
        requests.borrow_mut().clear();
        cx.update(|_, cx| view.update(cx, |page, cx| assert!(page.rows_changed("items", cx))));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(requests.borrow().contains(&(0..40)));
        cx.update(|window, cx| view.update(cx, |page, cx| {
            assert!(page.put_rows("items", 0, batch(0, 40), window, cx));
            assert_eq!(text(page, &key(40), cx), "b");
            assert!(page.input(&key(0)).is_none());
            match &page.kept.lists["items"].entity {
                Shown::List(list) => list.update(cx, |list, cx| list.show(48, cx)),
                Shown::Grid(grid) => grid.update(cx, |grid, cx| grid.show(48, cx)),
            }
        }));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let count = || requests.borrow().iter().filter(|r| **r == (40..80)).count();
        assert_eq!(count(), 1);
        cx.update(|window, cx| view.update(cx, |page, cx| {
            let mut invalid = batch(40, 0);
            invalid[39] = record(80, field(0));
            assert!(!page.put_rows("items", 40, invalid, window, cx));
            assert!(page.input(&key(0)).is_none());
            page.rows_failed("items", 40, cx);
        }));
        cx.run_until_parked();
        assert_eq!(count(), 2);
        cx.update(|window, cx| view.update(cx, |page, cx| {
            assert!(page.put_rows("items", 40, batch(40, 0), window, cx));
            assert_eq!(text(page, &key(0), cx), "a");
            assert_eq!(text(page, &key(40), cx), "b");
        }));
        cx.run_until_parked();
        assert_eq!(count(), 2);
    }
}

#[gpui::test]
fn a_late_echo_of_the_previous_submission_cannot_replace_a_newer_edit(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let (view, actions, cx) = open(cx);
        cx.update(|window, cx| view.update(cx, |page, cx| {
            start(page, grid, &[(0, "a")], window, cx);
            enter(&page.input(&key(0)).unwrap(), "a", cx);
        }));
        check_action(&actions, "r0", field(0).on, "a");
        let newer = cx.update(|window, cx| view.update(cx, |page, cx| {
            let editor = page.input(&key(0)).unwrap();
            editor.update(cx, |input, cx| input.insert("b", window, cx));
            let newer = text(page, &key(0), cx);
            assert!(newer.contains('a') && newer.contains('b'));
            assert!(page.rows_changed("items", cx));
            assert!(page.put_rows("items", 0, batch(0, 40), window, cx));
            assert!(page.input(&key(0)).is_none());
            assert!(page.put_rows("items", 40, vec![record(0, field(0).value("a"))], window, cx));
            assert_eq!(text(page, &key(0), cx), newer);
            newer
        }));
        pause(cx);
        assert!(actions.borrow().is_empty());
        cx.update(|_, cx| view.update(cx, |page, cx| enter(&page.input(&key(0)).unwrap(), &newer, cx)));
        check_action(&actions, "r0", field(0).on, &newer);
    }
}

#[gpui::test]
fn an_explicit_set_or_clear_in_the_gap_is_never_echoed_as_a_user_edit(cx: &mut TestAppContext) {
    for grid in [false, true] {
        for (command, expected) in [(Edit::Set("作者".into()), "作者"), (Edit::Clear, "")] {
            let (view, actions, cx) = open(cx);
            cx.update(|window, cx| view.update(cx, |page, cx| {
                let row = || record(0, field(0).send(SendWhen::Pause).value("原文"));
                page.set(items(grid, 120).into(), window, cx);
                assert!(page.put_rows("items", 0, vec![row()], window, cx));
                page.input(&key(0)).unwrap().update(cx, |input, cx| input.insert("草稿", window, cx));
                assert!(page.rows_changed("items", cx));
                assert!(page.put_rows("items", 0, batch(0, 40), window, cx));
                assert!(page.input(&key(0)).is_none());
                assert!(!page.edit(&key(0), Edit::Insert("没有光标".into()), window, cx));
                assert!(page.edit(&key(0), command, window, cx));
                assert!(page.input(&key(0)).is_none());
                page.shared.hand_over();
                assert!(page.put_rows("items", 40, vec![row()], window, cx));
                assert_eq!(text(page, &key(0), cx), expected);
                page.shared.hand_over();
            }));
            pause(cx);
            assert!(actions.borrow().is_empty());
        }
    }
}

#[gpui::test]
fn a_new_owner_of_the_same_key_gets_neither_the_draft_nor_a_late_change(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let (view, actions, cx) = open(cx);
        let old = cx.update(|window, cx| view.update(cx, |page, cx| {
            start(page, grid, &[(0, "a")], window, cx);
            let old = page.input(&key(0)).unwrap();
            assert!(page.rows_changed("items", cx));
            assert!(page.put_rows("items", 0, batch(0, 40), window, cx));
            let changed = field(0).send(SendWhen::Pause).on("new");
            assert!(page.put_rows("items", 40, vec![record(80, changed)], window, cx));
            assert_eq!(text(page, &key(0), cx), "");
            old
        }));
        cx.update(|window, cx| old.update(cx, |input, cx| {
            input.set_text("旧内容", window, cx);
            cx.emit(InputSent::Text("旧内容".into()));
            cx.emit(InputSent::Entered("旧内容".into()));
        }));
        pause(cx);
        cx.update(|_, cx| view.update(cx, |page, cx| {
            page.shared.hand_over();
            assert_eq!(text(page, &key(0), cx), "");
            enter(&page.input(&key(0)).unwrap(), "新内容", cx);
        }));
        check_action(&actions, "r80", Action::of(&"new"), "新内容");
    }
}

#[gpui::test]
fn a_pause_without_a_change_action_is_not_a_submission(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let (view, actions, cx) = open(cx);
        let row = || record(0, input(key(0), "回复").submit("save"));
        cx.update(|window, cx| view.update(cx, |page, cx| {
            page.set(items(grid, 120).into(), window, cx);
            assert!(page.put_rows("items", 0, vec![row()], window, cx));
            page.input(&key(0)).unwrap().update(cx, |input, cx| {
                input.insert("草稿", window, cx);
                cx.emit(InputSent::Text("草稿".into()));
            });
        }));
        pause(cx);
        assert!(actions.borrow().is_empty());
        cx.update(|window, cx| view.update(cx, |page, cx| {
            assert!(page.rows_changed("items", cx));
            assert!(page.put_rows("items", 0, batch(0, 40), window, cx));
            assert!(page.put_rows("items", 40, vec![row()], window, cx));
            assert_eq!(text(page, &key(0), cx), "草稿");
            page.shared.hand_over();
        }));
        assert!(actions.borrow().is_empty());
        cx.update(|_, cx| view.update(cx, |page, cx| enter(&page.input(&key(0)).unwrap(), "草稿", cx)));
        check_action(&actions, "r0", Action::of(&"save"), "草稿");
    }
}
