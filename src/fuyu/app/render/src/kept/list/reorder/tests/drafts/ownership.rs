use super::*;

fn away(page: &mut Page, grid: bool, window: &mut Window, cx: &mut Context<Page>) {
    start(page, grid, &[(0, "a"), (40, "b")], window, cx);
    assert!(page.rows_changed("items", cx));
    assert!(page.put_rows("items", 0, batch(0, 40), window, cx));
    assert_eq!(text(page, &key(40), cx), "b");
    assert!(page.input(&key(0)).is_none());
}

#[gpui::test]
fn rejected_prefixes_short_replies_and_retries_do_not_consume_the_absent_field(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let (view, actions, cx) = open(cx);
        cx.update(|window, cx| view.update(cx, |page, cx| {
            away(page, grid, window, cx);
            let pending = page.list_ends().unwrap();
            for last in [
                record(0, field(80)),
                record(80, field(0)),
                record(40, field(80)),
                record(80, field(40)),
                row_item("bad", " "),
                row_item("nested", "重键").extra(popover("详情", button("展开"), textarea(key(0), "内容"))),
            ] {
                assert!(!page.put_rows("items", 40, vec![record(0, field(0)), last], window, cx));
                assert!(page.input(&key(0)).is_none());
                assert_eq!(text(page, &key(40), cx), "b");
                assert_eq!(page.list_ends().unwrap(), pending);
            }
            assert!(!page.put_rows("items", 119, vec![record(0, field(0)), row_item("bad", "越界")], window, cx));
            page.rows_failed("items", 40, cx);
            assert!(page.put_rows("items", 80, vec![], window, cx));
            assert!(page.put_rows("items", 40, vec![row_item("new", "占一行")], window, cx));
            assert!(page.input(&key(0)).is_none());
            assert_eq!(page.list_ends().unwrap(), pending);
            assert!(page.put_rows("items", 41, vec![record(0, field(0))], window, cx));
            assert_eq!(text(page, &key(0), cx), "a");
            assert!(!page.put_rows("items", 80, vec![record(0, field(80))], window, cx));
            assert!(!page.put_rows("items", 80, vec![record(80, field(0))], window, cx));
            assert!(actions.borrow().is_empty());
        }));
    }
}

#[gpui::test]
fn both_moving_paths_check_purpose_and_the_authors_value(cx: &mut TestAppContext) {
    for grid in [false, true] {
        for direct in [false, true] {
            let (view, actions, cx) = open(cx);
            for changed in [
                field(0).on("different"), field(0).submit("different"), field(0).send(SendWhen::Pause),
                field(0).kind(InputKind::Password), field(0).kind(InputKind::Number), field(0).value("作者改了"),
                field(0).with_key("new-key".to_owned()),
            ] {
                cx.update(|window, cx| view.update(cx, |page, cx| {
                    page.set(column([button("换页")]).into(), window, cx);
                    start(page, grid, &[(0, "a"), (40, "b")], window, cx);
                    let old = page.input(&key(0)).unwrap();
                    assert!(page.rows_changed("items", cx));
                    if !direct {
                        assert!(page.put_rows("items", 0, batch(0, 40), window, cx));
                    }
                    assert!(page.put_rows("items", 40, vec![record(0, changed.clone())], window, cx));
                    assert_eq!(text(page, &changed.key, cx), changed.value);
                    assert_ne!(old.entity_id(), page.input(&changed.key).unwrap().entity_id());
                    enter(&old, "迟回", cx);
                    page.shared.hand_over();
                }));
                assert!(actions.borrow().is_empty());
            }
        }
    }
}

#[gpui::test]
fn the_same_place_rebinds_a_redraw_but_forgets_a_replaced_key(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let (view, actions, cx) = open(cx);
        cx.update(|window, cx| view.update(cx, |page, cx| {
            start(page, grid, &[(0, "a")], window, cx);
            assert!(page.rows_changed("items", cx));
            let rebound = field(0).value("不同初值").on("again");
            assert!(page.put_rows("items", 0, vec![record(0, rebound)], window, cx));
            assert_eq!(text(page, &key(0), cx), "a");
            enter(&page.input(&key(0)).unwrap(), "a", cx);
        }));
        check_action(&actions, "r0", Action::of(&"again"), "a");
        cx.update(|window, cx| view.update(cx, |page, cx| {
            let old = page.input(&key(0)).unwrap();
            old.update(cx, |editor, cx| editor.insert("新草稿", window, cx));
            assert!(page.rows_changed("items", cx));
            assert!(page.put_rows("items", 0, vec![record(0, field(80))], window, cx));
            assert!(page.input(&key(0)).is_none());
            assert_eq!(text(page, &key(80), cx), "");
            assert!(page.put_rows("items", 0, vec![record(0, field(0))], window, cx));
            assert_eq!(text(page, &key(0), cx), "");
            enter(&old, "旧键", cx);
        }));
        assert!(actions.borrow().is_empty());
    }
}

#[gpui::test]
fn other_lists_refresh_independently_but_a_key_given_away_cannot_be_reclaimed(cx: &mut TestAppContext) {
    for grid in [false, true] {
        for stolen in [false, true] {
            let (view, actions, cx) = open(cx);
            cx.update(|window, cx| view.update(cx, |page, cx| {
                page.set(column([items(grid, 120), list("other", 120)]).into(), window, cx);
                assert!(page.put_rows("items", 0, batch(0, 0), window, cx));
                let old = page.input(&key(0)).unwrap();
                old.update(cx, |editor, cx| editor.insert("a", window, cx));
                assert!(page.rows_changed("items", cx));
                assert!(page.put_rows("items", 0, batch(0, 40), window, cx));
                assert!(page.input(&key(0)).is_none());
                let version = page.list_ends().unwrap()[0].generation;
                assert!(page.rows_changed("other", cx));
                let other = if stolen { field(0) } else { field(80) };
                assert!(page.put_rows("other", 0, vec![record(0, other.clone())], window, cx));
                assert_eq!(text(page, &other.key, cx), "");
                assert_eq!(page.list_ends().unwrap()[0].generation, version);
                if stolen {
                    assert!(!page.put_rows("items", 40, batch(40, 0), window, cx));
                    assert!(page.put_rows("other", 0, vec![row_item("next", "下一条")], window, cx));
                }
                assert!(page.put_rows("items", 40, batch(40, 0), window, cx));
                assert_eq!(text(page, &key(0), cx), if stolen { "" } else { "a" });
                enter(&old, "旧值", cx);
            }));
            assert!(actions.borrow().is_empty());
        }
    }
}

#[gpui::test]
fn a_new_generation_or_tree_never_reanimates_the_waiting_record(cx: &mut TestAppContext) {
    for grid in [false, true] {
        for replace_tree in [false, true] {
            let (view, actions, cx) = open(cx);
            cx.update(|window, cx| view.update(cx, |page, cx| {
                away(page, grid, window, cx);
                let buffered = page.list_ends().unwrap()[0].generation;
                if replace_tree {
                    page.set(items(grid, 120).into(), window, cx);
                } else {
                    assert!(page.rows_changed("items", cx));
                }
                assert_ne!(page.list_ends().unwrap()[0].generation, buffered);
                assert!(page.put_rows("items", 40, batch(40, 0), window, cx));
                assert_eq!(text(page, &key(0), cx), "");
                assert!(actions.borrow().is_empty());
            }));
        }
    }
}

#[gpui::test]
fn returning_without_the_field_or_finishing_without_the_record_is_final(cx: &mut TestAppContext) {
    for grid in [false, true] {
        for removed in [false, true] {
            let (view, actions, cx) = open(cx);
            cx.update(|window, cx| view.update(cx, |page, cx| {
                away(page, grid, window, cx);
                if removed {
                    assert!(page.put_rows("items", 40, segment(40, 120), window, cx));
                    assert!(page.put_rows("items", 80, segment(80, 80), window, cx));
                } else {
                    assert!(page.put_rows("items", 40, segment(40, 0), window, cx));
                }
                assert!(page.input(&key(0)).is_none());
                assert!(page.put_rows("items", 40, batch(40, 0), window, cx));
                assert_eq!(text(page, &key(0), cx), "");
                assert!(actions.borrow().is_empty());
            }));
        }
    }
}

#[gpui::test]
fn claiming_one_key_displaces_the_whole_row_but_only_its_other_field_can_return(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let (view, actions, cx) = open(cx);
        let old = cx.update(|window, cx| view.update(cx, |page, cx| {
            page.set(items(grid, 120).into(), window, cx);
            let row = row_item("r0", "记录").extra(column([field(0), field(7)]));
            assert!(page.put_rows("items", 0, vec![row], window, cx));
            for (id, words) in [(0, "a"), (7, "原主人的字")] {
                page.input(&key(id)).unwrap().update(cx, |input, cx| input.insert(words, window, cx));
            }
            let old = page.input(&key(0)).unwrap().downgrade();
            assert!(page.rows_changed("items", cx));
            assert!(page.put_rows("items", 40, vec![record(40, field(7))], window, cx));
            assert!(page.input(&key(0)).is_none());
            assert_eq!(text(page, &key(7), cx), "");
            old
        }));
        cx.run_until_parked();
        assert!(old.upgrade().is_none());
        cx.update(|window, cx| view.update(cx, |page, cx| {
            assert!(page.put_rows("items", 80, vec![record(0, field(0))], window, cx));
            assert_eq!(text(page, &key(0), cx), "a");
            assert_eq!(text(page, &key(7), cx), "");
            page.shared.hand_over();
        }));
        assert!(actions.borrow().is_empty());
    }
}
