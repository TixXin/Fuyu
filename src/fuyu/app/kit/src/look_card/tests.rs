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
