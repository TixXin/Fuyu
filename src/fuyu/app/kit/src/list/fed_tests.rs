use std::{cell::RefCell, rc::Rc};

use gpui::{AppContext, Entity, Focusable, IntoElement, KeyUpEvent, ParentElement, Role, Styled, TestAppContext, VisualTestContext, div};

use super::{Group, List, ListDone, ListEvent, ListSpec, Row, Ways};
use crate::{context_menu::{MenuGroup, MenuItem, MenuSpec}, input::{Input, InputSent, InputSpec, SendWhen}, testing::{Log, Seen, show}};

#[derive(Clone, Debug, PartialEq)]
enum Told {
    Event(ListEvent),
    Done(ListDone),
    Box(InputSent),
}

fn press(at: usize) -> Told {
    press_at(at, at)
}

fn press_at(id: usize, at: usize) -> Told {
    Told::Event(ListEvent::Press { id: format!("r{id}").into(), at })
}

fn look(at: usize, on: bool) -> Told {
    Told::Done(ListDone::Peek { id: format!("r{at}").into(), on })
}

fn typed(words: &'static str) -> Told {
    Told::Box(InputSent::Text(words.into()))
}

type Both = (Entity<List>, Entity<Input>);

struct Pair {
    list: Entity<List>,
    input: Entity<Input>,
    log: Log<Told>,
}

fn pair(cx: &mut TestAppContext, send: SendWhen, ways: Ways, groups: Vec<Group>) -> (Pair, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let made = Rc::<RefCell<Option<Both>>>::default();
    let kept = Rc::clone(&made);
    let cx = show(cx, move |window, cx| {
        let mut kept = kept.borrow_mut();
        let (list, input) = kept.get_or_insert_with(|| {
            let input = cx.new(|cx| Input::new(InputSpec { name: "搜".into(), send, autofocus: true, ..InputSpec::default() }, window, cx));
            let list = cx.new(|cx| {
                let mut list = List::new(ListSpec { name: "历史".into(), total: 4, groups: groups.clone(), ..ListSpec::default() }, cx);
                list.set_ways(ways.clone(), cx);
                list.put_rows(0, (0..4).map(|at| Row { presses: true, ..Row::new(format!("r{at}"), format!("第 {at} 行")) }).collect(), cx);
                list.fed_by(Some(&input), cx);
                list
            });
            let (one, two, three) = (given.clone(), given.clone(), given.clone());
            cx.subscribe(&list, move |_, event: &ListEvent, _| {
                if !matches!(event, ListEvent::Need(_)) {
                    one.add(Told::Event(event.clone()));
                }
            })
            .detach();
            cx.subscribe(&list, move |_, done: &ListDone, _| two.add(Told::Done(done.clone()))).detach();
            cx.subscribe(&input, move |_, sent: &InputSent, _| three.add(Told::Box(sent.clone()))).detach();
            (list, input)
        });
        div().size_full().flex().flex_col().child(input.clone()).child(div().flex_1().min_h_0().child(list.clone())).into_any_element()
    });
    let (list, input) = made.borrow().clone().expect("both were drawn");
    (Pair { list, input, log }, cx)
}

fn words(pair: &Pair, cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx| pair.input.read(cx).text(cx).to_string())
}

#[gpui::test]
fn arrows_and_enter_go_to_the_list_with_or_without_words(cx: &mut TestAppContext) {
    let (pair, cx) = pair(cx, SendWhen::Every, Ways::default(), Vec::new());
    cx.keys("down down enter");
    assert_eq!(pair.log.take(), [press(2)]);
    cx.keys("a");
    assert_eq!(pair.log.take(), [typed("a")]);
    cx.keys("enter");
    assert!(pair.log.take().is_empty());
    give(&pair, &[0, 1, 2, 3], cx);
    cx.keys("enter down enter up enter");
    assert_eq!(pair.log.take(), [press(0), press(1), press(0)]);
    assert_eq!(words(&pair, cx), "a");
    assert!(cx.update(|window, cx| pair.input.focus_handle(cx).is_focused(window)));
}

#[gpui::test]
fn stale_search_rows_cannot_be_pressed_by_enter_or_digit(cx: &mut TestAppContext) {
    let (pair, cx) = pair(cx, SendWhen::Every, Ways { digits: Some(0), ..Ways::default() }, Vec::new());
    cx.keys("a backspace");
    assert_eq!(pair.log.take(), [typed("a"), typed("")]);
    cx.keys("enter 2");
    assert!(pair.log.take().is_empty());
    cx.update(|_, cx| pair.list.update(cx, |list, cx| {
        list.put_rows(0, vec![Row { presses: true, ..Row::new("late", "迟到的旧结果") }], cx);
    }));
    cx.keys("enter");
    assert!(pair.log.take().is_empty());
    cx.update(|_, cx| pair.list.update(cx, |list, cx| list.respec(list.spec.clone(), cx)));
    cx.keys("enter 2");
    assert!(pair.log.take().is_empty());
    give(&pair, &[7, 8], cx);
    cx.keys("enter 2");
    assert_eq!(pair.log.take(), [press_at(7, 0), press_at(8, 1)]);
}

#[gpui::test]
fn digits_choose_only_while_the_box_is_empty(cx: &mut TestAppContext) {
    let (pair, cx) = pair(cx, SendWhen::Every, Ways { digits: Some(1), ..Ways::default() }, Vec::new());
    cx.keys("2");
    assert_eq!(pair.log.take(), [press(2)]);
    cx.keys("9");
    assert_eq!(pair.log.take(), [typed("9")]);
    cx.keys("2");
    assert_eq!(pair.log.take(), [typed("92")]);
}

#[gpui::test]
fn holding_space_in_an_empty_box_looks_and_a_tap_keeps_it_open(cx: &mut TestAppContext) {
    let (pair, cx) = pair(cx, SendWhen::Every, Ways { peeks: true, ..Ways::default() }, Vec::new());
    let space = gpui::Keystroke::parse("space").expect("a key");
    cx.simulate_keystrokes("space");
    cx.wait(400);
    assert_eq!(pair.log.take(), [look(0, true)]);
    cx.simulate_event(KeyUpEvent { keystroke: space });
    assert_eq!(pair.log.take(), [look(0, false)]);

    cx.keys("space");
    assert_eq!(pair.log.take(), [look(0, true)]);
    cx.keys("down");
    assert_eq!(pair.log.take(), [look(0, false), look(1, true)]);
    cx.keys("space");
    cx.wait(400);
    assert_eq!(pair.log.take(), [look(1, false)]);
    cx.keys("space escape");
    assert_eq!(pair.log.take(), [look(1, true), look(1, false)]);

    cx.keys("a space");
    assert_eq!(pair.log.take(), [typed("a"), typed("a ")]);
    assert_eq!(words(&pair, cx), "a ");
}

#[gpui::test]
fn enter_waits_for_words_that_were_not_told_yet(cx: &mut TestAppContext) {
    let (pair, cx) = pair(cx, SendWhen::Pause, Ways::default(), Vec::new());
    cx.keys("a enter");
    assert_eq!(pair.log.take(), [Told::Box(InputSent::Entered("a".into()))]);
    cx.keys("enter");
    assert!(pair.log.take().is_empty());
    give(&pair, &[7], cx);
    cx.keys("enter");
    assert_eq!(pair.log.take(), [press_at(7, 0)]);
}

#[gpui::test]
fn words_given_by_the_program_start_the_list_again(cx: &mut TestAppContext) {
    let (pair, cx) = pair(cx, SendWhen::Every, Ways::default(), Vec::new());
    for words in ["词", "", ""] {
        cx.keys("down down");
        cx.update(|window, cx| pair.input.update(cx, |input, cx| input.set_text(words, window, cx)));
        cx.keys("enter");
        assert_eq!(pair.log.take(), [press(0)], "{words:?}");
    }
}

#[gpui::test]
fn heads_are_stepped_over(cx: &mut TestAppContext) {
    let group = |id: &'static str| Group { id: id.into(), title: id.into(), count: 2, collapsed: false };
    let (pair, cx) = pair(cx, SendWhen::Every, Ways::default(), vec![group("今天"), group("昨天")]);
    cx.keys("enter down down enter up enter end enter home enter");
    assert_eq!(pair.log.take(), [press(0), press(2), press(1), press(3), press(0)]);
}

#[gpui::test]
fn keys_of_the_row_menu_work_from_the_box(cx: &mut TestAppContext) {
    let menu = Rc::new(|_: &[gpui::SharedString], _: &mut gpui::Window, _: &mut gpui::App| MenuSpec {
        groups: vec![MenuGroup { items: vec![MenuItem::new("gone", "删掉").shortcut("Delete"), MenuItem::new("copy", "复制").shortcut("Ctrl+C")], ..MenuGroup::default() }],
        ..MenuSpec::default()
    });
    let (pair, cx) = pair(cx, SendWhen::Every, Ways { menu: Some(menu), ..Ways::default() }, Vec::new());
    let done = |item: &'static str| Told::Done(ListDone::Menu { rows: vec!["r0".into()], item: item.into() });
    cx.keys("delete secondary-c");
    assert_eq!(pair.log.take(), [done("gone"), done("copy")]);
    cx.keys("a delete secondary-c");
    assert_eq!(pair.log.take(), [typed("a")]);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn on_a_mac_command_backspace_deletes_the_row_only_while_the_box_is_empty(cx: &mut TestAppContext) {
    let menu = Rc::new(|_: &[gpui::SharedString], _: &mut gpui::Window, _: &mut gpui::App| MenuSpec { groups: vec![MenuGroup { items: vec![MenuItem::new("gone", "删掉").shortcut("Delete")], ..MenuGroup::default() }], ..MenuSpec::default() });
    let (pair, cx) = pair(cx, SendWhen::Every, Ways { menu: Some(menu), ..Ways::default() }, Vec::new());
    cx.keys("a cmd-backspace");
    assert_eq!(pair.log.take(), [typed("a"), typed("")]);
    assert_eq!(words(&pair, cx), "");
    give(&pair, &[0, 1, 2, 3], cx);
    cx.wait(1300);
    cx.keys("cmd-backspace");
    assert_eq!(pair.log.take(), [Told::Done(ListDone::Menu { rows: vec!["r0".into()], item: "gone".into() })]);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn on_a_mac_holding_command_backspace_empties_the_box_and_leaves_the_rows(cx: &mut TestAppContext) {
    let menu = Rc::new(|_: &[gpui::SharedString], _: &mut gpui::Window, _: &mut gpui::App| MenuSpec { groups: vec![MenuGroup { items: vec![MenuItem::new("gone", "删掉").shortcut("Delete")], ..MenuGroup::default() }], ..MenuSpec::default() });
    let (pair, cx) = pair(cx, SendWhen::Every, Ways { menu: Some(menu), ..Ways::default() }, Vec::new());
    cx.keys("a");
    for pause in [500, 90, 90, 90] {
        cx.simulate_keystrokes("cmd-backspace");
        cx.wait(pause);
    }
    assert_eq!(pair.log.take(), [typed("a"), typed("")]);
    give(&pair, &[0, 1, 2, 3], cx);
    cx.wait(1300);
    cx.keys("cmd-backspace");
    assert_eq!(pair.log.take(), [Told::Done(ListDone::Menu { rows: vec!["r0".into()], item: "gone".into() })]);
}

#[gpui::test]
fn a_click_on_a_row_leaves_the_keyboard_in_the_box(cx: &mut TestAppContext) {
    let (pair, cx) = pair(cx, SendWhen::Every, Ways::default(), Vec::new());
    cx.press(Role::ListItem, "第 2 行");
    assert_eq!(pair.log.take(), [press(2)]);
    assert!(cx.update(|window, cx| pair.input.focus_handle(cx).is_focused(window)));
    cx.update(|_, cx| pair.list.update(cx, |list, cx| list.fed_by(None, cx)));
    cx.keys("down enter");
    assert_eq!(pair.log.take(), [Told::Box(InputSent::Entered("".into()))]);
}

fn give(pair: &Pair, rows: &[usize], cx: &mut VisualTestContext) {
    let rows: Vec<_> = rows.iter().map(|at| Row { presses: true, ..Row::new(format!("r{at}"), format!("第 {at} 行")) }).collect();
    cx.update(|_, cx| {
        pair.list.update(cx, |list, cx| {
            let spec = ListSpec { total: rows.len(), ..list.spec.clone() };
            list.respec(spec, cx);
            list.put_rows(0, rows, cx);
        });
    });
}

fn pressed(pair: &Pair, cx: &mut VisualTestContext) -> String {
    cx.keys("enter");
    match pair.log.take().as_slice() {
        [Told::Event(ListEvent::Press { id, .. })] => id.to_string(),
        other => panic!("{other:?}"),
    }
}

#[gpui::test]
fn the_chosen_row_stays_chosen_when_late_ones_come_above_it(cx: &mut TestAppContext) {
    let (pair, cx) = pair(cx, SendWhen::Every, Ways::default(), Vec::new());
    give(&pair, &[9, 0, 1, 2, 3], cx);
    cx.run_until_parked();
    assert_eq!(pressed(&pair, cx), "r9");

    cx.keys("down down");
    give(&pair, &[8, 9, 0, 1, 2, 3], cx);
    give(&pair, &[7, 6, 8, 9, 0, 1, 2, 3], cx);
    cx.run_until_parked();
    assert_eq!(pressed(&pair, cx), "r1");

    give(&pair, &[5, 1], cx);
    cx.run_until_parked();
    assert_eq!(pressed(&pair, cx), "r1");

    cx.keys("up");
    give(&pair, &[4, 5, 1], cx);
    cx.run_until_parked();
    assert_eq!(pressed(&pair, cx), "r5");

    cx.keys("a");
    pair.log.take();
    give(&pair, &[3, 4, 5, 1], cx);
    cx.run_until_parked();
    assert_eq!(pressed(&pair, cx), "r3");
}

#[gpui::test]
fn what_was_typed_for_shows_at_once_under_a_resting_mouse(cx: &mut TestAppContext) {
    let (pair, cx) = pair(cx, SendWhen::Every, Ways::default(), Vec::new());
    cx.update(|_, cx| pair.list.update(cx, |list, cx| list.pointer(true, cx)));
    cx.wait(3_000);
    cx.keys("a");
    pair.log.take();
    give(&pair, &[7, 8], cx);
    cx.run_until_parked();
    assert_eq!(pressed(&pair, cx), "r7");

    give(&pair, &[], cx);
    cx.wait(3_000);
    give(&pair, &[5], cx);
    cx.run_until_parked();
    assert_eq!(pressed(&pair, cx), "r5");
}
