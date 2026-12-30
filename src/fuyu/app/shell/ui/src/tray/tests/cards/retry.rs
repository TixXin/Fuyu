use std::{cell::RefCell, rc::Rc};

use app_shell_core::tray::TrayStyle;
use gpui::{
    App, Context, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, Pixels, Point,
    TestAppContext, Window, accesskit, point, px,
};

use super::{Bench, bench, plugin_card};
use crate::{
    Standing,
    tray::{TrayCard, TrayState, retry::accessible_retry},
};

const IDS: [&str; 2] = ["rust", "node"];
type Calls = Rc<RefCell<Vec<(String, u8)>>>;

fn publish(tray: &mut TrayCard, versions: [Option<u8>; 2], calls: Calls, cx: &mut Context<TrayCard>) {
    let cards = IDS.into_iter().zip(versions).map(|(id, version)| {
        let mut card = plugin_card(id);
        card.title = "Clock".into();
        card.standing = Standing::Stuck;
        (card, version)
    }).collect();
    tray.update_with_retries(cards, move |id, version, _| {
        calls.borrow_mut().push((id.to_owned(), *version));
    }, |_| {}, cx);
}

fn sync(bench: &mut Bench, versions: [Option<u8>; 2], calls: &Calls) {
    bench.card.update(bench.cx, |tray, cx| publish(tray, versions, calls.clone(), cx));
    bench.cx.run_until_parked();
}

fn pair(cx: &mut TestAppContext) -> (Bench<'_>, Calls) {
    let mut bench = bench(cx);
    let calls = Calls::default();
    bench.state(|state| *state = TrayState::default());
    bench.settings(TrayStyle::Entry, &IDS);
    sync(&mut bench, [Some(1); 2], &calls);
    bench.click();
    (bench, calls)
}

fn buttons(bench: &mut Bench) -> Vec<(accesskit::NodeId, Point<Pixels>)> {
    bench.there().update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let scale = f64::from(window.scale_factor());
        let middle = |a, b| px(((a + b) / 2.0 / scale) as f32);
        let mut buttons: Vec<_> = tree.nodes.iter().filter_map(|(id, node)| {
            if node.role() != gpui::Role::Button || node.label() != Some("Retry") { return None }
            assert!(node.supports_action(accesskit::Action::Click));
            let area = node.bounds().unwrap();
            Some((*id, point(middle(area.x0, area.x1), middle(area.y0, area.y1))))
        }).collect();
        buttons.sort_by(|a, b| a.1.y.partial_cmp(&b.1.y).unwrap());
        buttons
    })
}

fn accessible(bench: &Bench, index: usize) -> impl Fn(&mut Window, &mut App) + use<> {
    let action = bench.cx.read(|cx| {
        let tray = bench.card.read(cx);
        let card = &tray.state().cards[index];
        accessible_retry(bench.card.downgrade(), card.plugin.clone(), tray.retries.button(card))
    });
    move |window, cx| action(None, window, cx)
}

#[gpui::test]
fn replacing_an_identical_card_retires_only_its_accessible_button(cx: &mut TestAppContext) {
    let (mut bench, calls) = pair(cx);
    let mut versions = [Some(1); 2];
    for index in 0..2 {
        let other = 1 - index;
        let before = buttons(&mut bench);
        let old = accessible(&bench, index);
        let neighbour = accessible(&bench, other);
        versions[index] = Some(2);
        sync(&mut bench, versions, &calls);
        let after = buttons(&mut bench);
        assert_eq!(before[index].1, after[index].1);
        assert_ne!(before[index].0, after[index].0);
        assert_eq!(before[other], after[other]);
        let mut there = bench.there();
        there.update(old);
        assert!(calls.borrow().is_empty());
        there.update(neighbour);
        there.update(accessible(&bench, index));
        assert_eq!(calls.take(), [
            (IDS[other].to_owned(), versions[other].unwrap()),
            (IDS[index].to_owned(), 2),
        ]);
        assert!(bench.deeds().is_empty());
        assert!(bench.open());
    }
}

#[gpui::test]
fn a_mouse_press_survives_redraws_but_not_a_new_owner_at_the_same_position(cx: &mut TestAppContext) {
    let (mut bench, calls) = pair(cx);
    let mut versions = [Some(1); 2];
    for index in 0..2 {
        let at = buttons(&mut bench)[index].1;
        let mut there = bench.there();
        there.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        versions[index] = Some(2);
        sync(&mut bench, versions, &calls);
        assert_eq!(buttons(&mut bench)[index].1, at);
        there.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        assert!(calls.borrow().is_empty());

        there.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        sync(&mut bench, versions, &calls);
        bench.state(|state| state.version = IDS[index].into());
        versions[1 - index] = Some(3);
        sync(&mut bench, versions, &calls);
        assert_eq!(buttons(&mut bench)[index].1, at);
        there.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        assert_eq!(calls.take(), [(IDS[index].to_owned(), 2)]);
        assert!(bench.deeds().is_empty());
    }
}

#[gpui::test]
fn keyboard_focus_stays_but_a_held_activation_does_not_move_to_the_next_install(cx: &mut TestAppContext) {
    let (mut bench, calls) = pair(cx);
    let mut versions = [Some(1); 2];
    for (index, key) in ["space", "enter"].into_iter().enumerate() {
        for _ in 0..20 {
            bench.keys("right");
            if bench.focused().as_deref() == Some("Retry") { break }
        }
        assert_eq!(bench.focused().as_deref(), Some("Retry"));
        let mut there = bench.there();
        let keystroke = Keystroke::parse(key).unwrap();
        there.simulate_keystrokes(key);
        versions[index] = Some(2);
        sync(&mut bench, versions, &calls);
        assert_eq!(bench.focused().as_deref(), Some("Retry"));
        there.simulate_event(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: true,
            prefer_character_input: false,
        });
        there.simulate_event(KeyUpEvent { keystroke });
        assert!(calls.borrow().is_empty());
        bench.keys(key);
        assert_eq!(calls.take(), [(IDS[index].to_owned(), 2)]);
        assert!(bench.deeds().is_empty());
    }
}

#[gpui::test]
fn withdrawn_or_unproven_retries_never_fall_back_to_the_plugin_name(cx: &mut TestAppContext) {
    let (mut bench, calls) = pair(cx);
    for index in 0..2 {
        let old = accessible(&bench, index);
        let mut there = bench.there();
        bench.settings(TrayStyle::Entry, &[IDS[1 - index]]);
        bench.settings(TrayStyle::Entry, &IDS);
        there.update(old);
        let withdrawn = accessible(&bench, index);
        bench.state(|state| state.cards[index].empty = true);
        bench.state(|state| state.cards[index].empty = false);
        there.update(withdrawn);
        let mut missing = [Some(1); 2];
        missing[index] = None;
        sync(&mut bench, missing, &calls);
        there.update(accessible(&bench, index));
        there.simulate_click(buttons(&mut bench)[index].1, Modifiers::default());
        assert!(calls.borrow().is_empty());
        assert!(bench.deeds().is_empty());
        sync(&mut bench, [Some(1); 2], &calls);
        there.update(accessible(&bench, index));
        assert_eq!(calls.take(), [(IDS[index].to_owned(), 1)]);
    }
}

#[gpui::test]
fn a_card_replaced_after_activation_before_defer_never_reaches_the_host(cx: &mut TestAppContext) {
    let (mut bench, calls) = pair(cx);
    let mut versions = [Some(1); 2];
    for index in 0..2 {
        let activate = accessible(&bench, index);
        let mut there = bench.there();
        there.update(|window, cx| {
            activate(window, cx);
            assert!(calls.borrow().is_empty());
            versions[index] = Some(2);
            bench.card.update(cx, |tray, cx| publish(tray, versions, calls.clone(), cx));
        });
        there.run_until_parked();
        assert!(calls.borrow().is_empty());
        assert!(bench.deeds().is_empty());
        there.update(accessible(&bench, index));
        assert_eq!(calls.take(), [(IDS[index].to_owned(), 2)]);
    }
}

#[gpui::test]
fn reopening_the_kept_window_does_not_revive_the_previous_buttons(cx: &mut TestAppContext) {
    let (mut bench, calls) = pair(cx);
    let old = [accessible(&bench, 0), accessible(&bench, 1)];
    let window = bench.window();
    bench.click();
    assert!(!bench.open());
    bench.wait(500);
    bench.click();
    assert!(bench.open());
    assert_eq!(bench.window(), window);
    let mut there = bench.there();
    for action in old {
        there.update(action);
    }
    assert!(calls.borrow().is_empty());
    for index in 0..2 {
        there.update(accessible(&bench, index));
    }
    assert_eq!(calls.take(), IDS.map(|id| (id.to_owned(), 1)));
    assert!(bench.deeds().is_empty());
}
