mod pending;

use std::{cell::RefCell, rc::Rc};

use app_kit::textarea::{Textarea as Editor, TextareaSent};
use fuyu_api::Edit;
use fuyu_view::{Action, List, Node, SendWhen, Textarea, button, column, row_item, text, textarea};
use gpui::{Entity, Focusable, Role, TestAppContext, VisualTestContext};
use serde_json::json;

use super::{edit, paste_picture, type_in};
use crate::support::{Seen, act, set, show};
use pending::cards;

fn note() -> Textarea {
    textarea("note", "备注").on("words").send(SendWhen::Enter).submit("send").pictures(2).on_pictures("keep")
}

fn in_row(row: &str, area: Textarea) -> Node {
    List::of("items", [row_item(row, "条目").extra(area)]).into()
}

fn two(cx: &mut VisualTestContext) {
    type_in(cx, "备注", "草稿");
    paste_picture(cx, 1);
    paste_picture(cx, 2);
    cx.keys("enter");
}

#[gpui::test]
fn a_progress_redraw_keeps_the_draft_focus_and_ordered_submission(cx: &mut TestAppContext) {
    let tree = |area: Textarea, progress: &str| column([Node::from(area), text(progress).into()]);
    let ([card], cx) = cards(cx, tree(note(), "开始"));
    two(cx);
    card.finish(2, cx);
    assert!(card.take().is_empty());
    let focus = cx.update(|window, cx| window.focused(cx).unwrap());
    set(&card.page, cx, tree(note().pictures(3).value("另一个初值").placeholder("提示"), "更新中"));
    set(&card.page, cx, tree(note(), "完成"));
    assert!(cx.update(|window, _| focus.is_focused(window)));
    assert_eq!(cx.need(Role::MultilineTextInput, "备注").value(), Some("草稿"));
    assert!(card.take().is_empty());
    card.finish(1, cx);
    assert_eq!(card.take(), [act("keep", json!([1, 2])), act("send", "草稿")]);
    cx.simulate_input("字");
    cx.keys("enter");
    assert_eq!(card.take(), [act("send", "草稿字")]);
}

#[gpui::test]
fn a_failed_first_picture_releases_the_second_without_confirming(cx: &mut TestAppContext) {
    let ([card], cx) = cards(cx, note());
    two(cx);
    card.finish(2, cx);
    assert!(card.take().is_empty());
    card.fail(1, cx);
    assert_eq!(card.take(), [act("keep", json!([2]))]);
    cx.keys("enter");
    assert_eq!(card.take(), [act("send", "草稿")]);
}

#[gpui::test]
fn removing_the_first_picture_resumes_the_original_enter_once(cx: &mut TestAppContext) {
    let ([card], cx) = cards(cx, note());
    two(cx);
    card.finish(2, cx);
    assert!(card.take().is_empty());
    cx.press(Role::Button, "删除 图片 1");
    assert_eq!(card.take(), [act("keep", json!([2])), act("send", "草稿")]);
    card.late(1, cx);
    assert!(card.take().is_empty());
}

#[gpui::test]
fn a_new_picture_action_discards_both_the_job_and_the_buffered_picture(cx: &mut TestAppContext) {
    let ([card], cx) = cards(cx, note());
    two(cx);
    card.finish(2, cx);
    set(&card.page, cx, note().on_pictures("other"));
    assert!(cx.node(Role::Image, "图片 1").is_none());
    assert_eq!(cx.need(Role::MultilineTextInput, "备注").value(), Some("草稿"));
    paste_picture(cx, 3);
    card.late(1, cx);
    assert!(card.take().is_empty());
    card.finish(3, cx);
    assert_eq!(card.take(), [act("other", json!([3]))]);
    cx.keys("enter");
    assert_eq!(card.take(), [act("send", "草稿")]);
}

#[gpui::test]
fn a_picture_change_leaves_an_independent_pause_alone(cx: &mut TestAppContext) {
    let area = note().send(SendWhen::Pause);
    let ([card], cx) = cards(cx, area.clone());
    type_in(cx, "备注", "等停手");
    paste_picture(cx, 1);
    set(&card.page, cx, area.on_pictures("other"));
    card.late(1, cx);
    assert!(card.take().is_empty());
    cx.wait(1_000);
    assert_eq!(card.take(), [act("words", "等停手")]);
    paste_picture(cx, 2);
    card.finish(2, cx);
    assert_eq!(card.take(), [act("other", json!([2]))]);
}

#[gpui::test]
fn restoring_the_original_receiver_does_not_revive_old_work(cx: &mut TestAppContext) {
    let mut removed = note();
    removed.on_pictures = Action::default();
    let ([card], cx) = cards(cx, note());
    for changed in [note().on_pictures("other"), removed, note().pictures(0), note().disabled(true)] {
        assert!(edit(&card.page, cx, "note", Edit::Clear));
        two(cx);
        card.finish(2, cx);
        set(&card.page, cx, changed);
        set(&card.page, cx, note());
        card.late(1, cx);
        assert!(card.take().is_empty());
        assert!(cx.node(Role::Image, "图片 1").is_none());
        cx.press(Role::MultilineTextInput, "备注");
        paste_picture(cx, 3);
        card.finish(3, cx);
        assert_eq!(card.take(), [act("keep", json!([3]))]);
    }
}

#[gpui::test]
fn changing_only_submit_keeps_the_pictures_but_requires_a_fresh_enter(cx: &mut TestAppContext) {
    let ([card], cx) = cards(cx, note());
    two(cx);
    card.finish(2, cx);
    set(&card.page, cx, note().submit("new"));
    card.finish(1, cx);
    assert_eq!(card.take(), [act("keep", json!([1, 2]))]);
    cx.keys("enter");
    assert_eq!(card.take(), [act("new", "草稿")]);

    paste_picture(cx, 3);
    cx.keys("enter");
    set(&card.page, cx, note());
    set(&card.page, cx, note().submit("new"));
    card.finish(3, cx);
    assert_eq!(card.take(), [act("keep", json!([3]))]);
    paste_picture(cx, 4);
    cx.keys("enter");
    set(&card.page, cx, note());
    cx.keys("enter");
    card.finish(4, cx);
    assert_eq!(card.take(), [act("keep", json!([4])), act("send", "草稿")]);
}

#[gpui::test]
fn withdrawing_submit_does_not_redirect_an_old_enter_to_on(cx: &mut TestAppContext) {
    let ([card], cx) = cards(cx, note());
    two(cx);
    let mut changed = note();
    changed.submit = Action::default();
    set(&card.page, cx, changed);
    card.finish(1, cx);
    assert_eq!(card.take(), [act("keep", json!([1]))]);
    card.finish(2, cx);
    assert_eq!(card.take(), [act("keep", json!([2]))]);
    cx.keys("enter");
    assert_eq!(card.take(), [act("words", "草稿")]);
}

#[gpui::test]
fn removing_the_last_job_cannot_confirm_the_replacement_submit(cx: &mut TestAppContext) {
    let ([card], cx) = cards(cx, note());
    type_in(cx, "备注", "未确认");
    paste_picture(cx, 1);
    cx.keys("enter");
    set(&card.page, cx, note().submit("new"));
    cx.press(Role::Button, "删除 图片 1");
    card.late(1, cx);
    assert!(card.take().is_empty());
    cx.press(Role::MultilineTextInput, "备注");
    cx.keys("enter");
    assert_eq!(card.take(), [act("new", "未确认")]);
}

#[gpui::test]
fn a_changed_enter_rule_cannot_confirm_a_pending_submission(cx: &mut TestAppContext) {
    let every = note().send(SendWhen::Every);
    let ([card], cx) = cards(cx, every.clone().enter_submits());
    type_in(cx, "备注", "甲");
    assert_eq!(card.take(), [act("words", "甲")]);
    paste_picture(cx, 1);
    cx.keys("enter");
    set(&card.page, cx, every.clone());
    card.finish(1, cx);
    assert_eq!(card.take(), [act("keep", json!([1]))]);
    cx.keys("secondary-enter");
    assert_eq!(card.take(), [act("send", "甲")]);

    paste_picture(cx, 2);
    cx.keys("secondary-enter");
    set(&card.page, cx, note());
    set(&card.page, cx, every);
    card.finish(2, cx);
    assert_eq!(card.take(), [act("keep", json!([2]))]);
}

#[gpui::test]
fn a_changed_text_action_does_not_adopt_a_draft_on_timeout_blur_or_handover(cx: &mut TestAppContext) {
    let area = note().send(SendWhen::Pause);
    let tree = |area: Textarea| column([Node::from(area), button("保存").on("save").into()]);
    let ([card], cx) = cards(cx, tree(area.clone()));
    type_in(cx, "备注", "旧内容");
    paste_picture(cx, 1);
    set(&card.page, cx, tree(area.on("changed").value("新字段")));
    card.finish(1, cx);
    assert_eq!(card.take(), [act("keep", json!([1]))]);
    cx.wait(1_000);
    cx.press(Role::Button, "保存");
    assert_eq!(card.take(), [json!({"action": "\"save\""})]);
    assert!(edit(&card.page, cx, "note", Edit::Clear));
    type_in(cx, "备注", "新内容");
    cx.wait(1_000);
    assert_eq!(card.take(), [act("changed", "新内容")]);
}

#[gpui::test]
fn rejecting_a_late_picture_does_not_flush_another_field(cx: &mut TestAppContext) {
    let tree = |area: Textarea| column([area, textarea("other", "旁边").on("elsewhere")]);
    let ([card], cx) = cards(cx, tree(note()));
    two(cx);
    card.finish(2, cx);
    type_in(cx, "旁边", "留着");
    set(&card.page, cx, tree(note().on_pictures("other")));
    card.late(1, cx);
    assert!(card.take().is_empty());
    cx.simulate_input("字");
    cx.wait(1_000);
    assert_eq!(card.take(), [act("elsewhere", "留着字")]);
}

#[gpui::test]
fn a_send_mode_change_does_not_turn_an_enter_only_draft_into_an_edit(cx: &mut TestAppContext) {
    let ([card], cx) = cards(cx, note());
    two(cx);
    set(&card.page, cx, note().send(SendWhen::Pause));
    card.finish(2, cx);
    card.finish(1, cx);
    assert_eq!(card.take(), [act("keep", json!([1, 2]))]);
    cx.wait(1_000);
    assert!(card.take().is_empty());
    cx.keys("secondary-enter");
    assert_eq!(card.take(), [act("send", "草稿")]);
}

#[gpui::test]
fn words_waiting_for_the_pause_are_handed_over_when_a_redraw_ends_the_waiting(cx: &mut TestAppContext) {
    let area = note().send(SendWhen::Pause);
    let ([card], cx) = cards(cx, area.clone());
    for changed in [area.clone().disabled(true), note()] {
        type_in(cx, "备注", "尾");
        let typed = cx.need(Role::MultilineTextInput, "备注").value().map(str::to_owned);
        set(&card.page, cx, changed);
        assert_eq!(card.take(), [act("words", typed)]);
        cx.wait(1_000);
        assert!(card.take().is_empty());
        set(&card.page, cx, area.clone());
    }
}

#[gpui::test]
fn lines_added_by_the_plugin_reach_a_draft_at_its_end_once(cx: &mut TestAppContext) {
    let area = note().send(SendWhen::Pause).value("甲");
    let ([card], cx) = cards(cx, area.clone());
    type_in(cx, "备注", "乙丙");
    cx.keys("left");
    for on in ["v2", "v3"] {
        set(&card.page, cx, area.clone().on(on).value("甲\n丙"));
        let now = cx.need(Role::MultilineTextInput, "备注").value().map(str::to_owned);
        assert_eq!(now.as_deref().map(|now| now.matches("丙").count()), Some(2));
        assert!(now.is_some_and(|now| now.ends_with("\n丙")));
    }
}

#[gpui::test]
fn a_row_redraw_keeps_its_work_but_the_same_key_in_a_new_row_cannot_inherit_it(cx: &mut TestAppContext) {
    let ([card], cx) = cards(cx, in_row("a", note()));
    two(cx);
    card.finish(2, cx);
    set(&card.page, cx, in_row("a", note()));
    card.finish(1, cx);
    assert_eq!(card.take(), [
        json!({"action": "\"keep\"", "list": "items", "row": "a", "value": [1, 2]}),
        json!({"action": "\"send\"", "list": "items", "row": "a", "value": "草稿"}),
    ]);
    paste_picture(cx, 3);
    cx.keys("enter");
    set(&card.page, cx, in_row("b", note()));
    card.late(3, cx);
    assert!(card.take().is_empty());
    type_in(cx, "备注", "乙");
    paste_picture(cx, 4);
    cx.keys("enter");
    card.finish(4, cx);
    assert_eq!(card.take(), [
        json!({"action": "\"keep\"", "list": "items", "row": "b", "value": [4]}),
        json!({"action": "\"send\"", "list": "items", "row": "b", "value": "乙"}),
    ]);
}

#[gpui::test]
fn a_node_wire_textarea_rebound_in_place_has_the_same_row_contract(cx: &mut TestAppContext) {
    let wire = |action: &str| {
        serde_json::from_value::<Node>(json!({"textarea": {
            "key": "note", "name": "备注", "send": "enter", "pictures": 2,
            "on": "\"words\"", "submit": "\"send\"", "on_pictures": format!("\"{action}\"")
        }})).unwrap()
    };
    assert_eq!(wire("keep"), Node::from(note()));
    let row = |action| row_item("a", "条目").extra(wire(action));
    let ([card], cx) = cards(cx, List::of("items", [row("keep")]));
    two(cx);
    card.finish(2, cx);
    cx.update(|window, cx| card.page.update(cx, |page, cx| {
        assert!(page.put_rows("items", 0, vec![row("new")], window, cx));
    }));
    cx.run_until_parked();
    card.late(1, cx);
    assert!(card.take().is_empty());
    cx.press(Role::MultilineTextInput, "备注");
    paste_picture(cx, 3);
    paste_picture(cx, 4);
    cx.keys("enter");
    card.finish(4, cx);
    assert!(card.take().is_empty());
    card.finish(3, cx);
    assert_eq!(card.take(), [
        json!({"action": "\"new\"", "list": "items", "row": "a", "value": [3, 4]}),
        json!({"action": "\"send\"", "list": "items", "row": "a", "value": "草稿"}),
    ]);
}

type Editors = Rc<RefCell<Vec<Entity<Editor>>>>;

fn track_editors(cx: &mut TestAppContext) -> (Editors, gpui::Subscription) {
    let editors = Rc::new(RefCell::new(Vec::new()));
    let created = editors.clone();
    let watching = cx.update(|cx| cx.observe_new::<Editor>(move |_, _, cx| created.borrow_mut().push(cx.entity())));
    (editors, watching)
}

#[gpui::test]
fn a_late_batch_cannot_borrow_a_new_receipt_after_a_round_trip(cx: &mut TestAppContext) {
    let (editors, _watching) = track_editors(cx);
    let ([card], cx) = cards(cx, note());
    two(cx);
    card.finish(2, cx);
    let area = editors.borrow()[0].clone();
    let old = cx.update(|_, cx| area.read(cx).pictures());
    assert_eq!(old.len(), 1);
    set(&card.page, cx, note().on_pictures("other"));
    set(&card.page, cx, note());
    card.late(1, cx);
    paste_picture(cx, 3);
    paste_picture(cx, 4);
    card.finish(4, cx);
    cx.update(|_, cx| area.update(cx, |_, cx| cx.emit(TextareaSent::Given(old))));
    cx.run_until_parked();
    assert!(card.take().is_empty());
    card.finish(3, cx);
    assert_eq!(card.take(), [act("keep", json!([3, 4]))]);
}

#[gpui::test]
fn same_named_cards_cannot_take_each_others_work(cx: &mut TestAppContext) {
    let (editors, _watching) = track_editors(cx);
    let ([left, right], cx) = cards(cx, note());
    let left_box = editors.borrow()[0].clone();
    let right_box = editors.borrow()[1].clone();
    cx.update(|window, cx| left_box.update(cx, |area, cx| area.focus(window, cx)));
    cx.run_until_parked();
    cx.simulate_input("甲");
    paste_picture(cx, 1);
    cx.keys("enter");
    cx.update(|window, cx| right_box.update(cx, |area, cx| area.focus(window, cx)));
    cx.run_until_parked();
    cx.simulate_input("乙");
    paste_picture(cx, 1);
    cx.keys("enter");
    set(&left.page, cx, note().on_pictures("changed"));
    left.late(1, cx);
    assert!(left.take().is_empty() && right.take().is_empty());
    assert!(cx.update(|window, cx| right_box.focus_handle(cx).is_focused(window)));
    right.finish(1, cx);
    assert_eq!(right.take(), [act("keep", json!([1])), act("send", "乙")]);
    assert!(left.take().is_empty());
}

#[gpui::test]
fn a_removed_editor_cannot_write_or_submit_to_its_replacement(cx: &mut TestAppContext) {
    let (editors, _watching) = track_editors(cx);
    let area = note().send(SendWhen::Pause).enter_submits();
    let ([card], cx) = cards(cx, area.clone());
    let old = editors.borrow()[0].clone();
    two(cx);
    set(&card.page, cx, text("移走"));
    set(&card.page, cx, area);
    type_in(cx, "备注", "新草稿");
    card.late(1, cx);
    card.late(2, cx);
    cx.update(|window, cx| old.update(cx, |old, cx| {
        old.set_text("旧框", window, cx);
        cx.emit(TextareaSent::Text("旧框".into()));
        cx.emit(TextareaSent::Given(vec!["9".into()]));
        old.enter(cx);
    }));
    cx.run_until_parked();
    assert!(card.take().is_empty());
    cx.keys("enter");
    assert_eq!(card.take(), [act("send", "新草稿")]);
}

#[gpui::test]
fn queued_events_cannot_outlive_their_bindings_even_if_the_actions_return(cx: &mut TestAppContext) {
    let (editors, _watching) = track_editors(cx);
    let original = note().send(SendWhen::Pause).enter_submits();
    let (page, told, cx) = show(cx, original.clone());
    let area = editors.borrow()[0].clone();
    cx.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.set_text("旧字", window, cx);
            cx.emit(TextareaSent::Text("旧字".into()));
            area.enter(cx);
        });
        page.update(cx, |page, cx| {
            page.set(original.clone().on("other").submit("other").into(), window, cx);
            page.set(original.into(), window, cx);
        });
    });
    cx.run_until_parked();
    assert!(told.take().is_empty());
    type_in(cx, "备注", "新字");
    cx.keys("enter");
    assert_eq!(told.take(), [act("send", "新字")]);
}
