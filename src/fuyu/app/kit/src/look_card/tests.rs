use gpui::TestAppContext;

use super::*;
use crate::testing::{Log, Seen, show};

#[gpui::test]
fn a_look_is_put_on_with_a_press(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        LookCard::new("night", "午夜", Colors { base: 0x0d_182e, accent: 0x5e_b4ff }).on_press(move |_, _| log.add("night"))
    });
    cx.press(Role::RadioButton, "午夜");
    assert_eq!(log.take(), ["night"]);
}

#[test]
fn words_stay_readable_on_any_base() {
    assert_eq!(Colors { base: 0xf6_efe2, accent: 0 }.ink(), DARK_INK);
    assert_eq!(Colors { base: 0x0d_182e, accent: 0 }.ink(), LIGHT_INK);
}

#[test]
fn arrows_walk_the_wall_and_stop_at_its_edges() {
    assert_eq!(stepped("right", 0, 3, 7), Some(1));
    assert_eq!(stepped("down", 3, 3, 7), Some(6));
    assert_eq!(stepped("up", 6, 3, 7), Some(3));
    assert_eq!(stepped("end", 0, 3, 7), Some(6));
    for (key, at) in [("left", 0), ("right", 6), ("up", 2), ("down", 5), ("a", 1)] {
        assert_eq!(stepped(key, at, 3, 7), None, "{key} {at}");
    }
}

#[gpui::test]
fn play_button_activates_once_with_enter_and_space(cx: &mut TestAppContext) {
    let plays = Log::default();
    let presses = Log::default();
    let (heard, picked) = (plays.clone(), presses.clone());
    let cx = show(cx, move |_, _| {
        let (heard, picked) = (heard.clone(), picked.clone());
        LookCard::new("night", "午夜", Colors { base: 0x0d_182e, accent: 0x5e_b4ff })
            .on_hover(move |on, _, _| heard.add(on))
            .on_press(move |_, _| picked.add("night"))
    });
    cx.keys("tab tab enter");
    assert_eq!(plays.take(), [true]);
    assert!(presses.take().is_empty());
    cx.keys("space");
    assert_eq!(plays.take(), [true]);
    assert!(presses.take().is_empty());
}
