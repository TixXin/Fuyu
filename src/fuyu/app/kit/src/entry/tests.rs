use gpui::TestAppContext;

use super::*;
use crate::{testing::{Log, Seen, show}, toggle::Toggle};

#[gpui::test]
fn the_switch_in_a_row_does_not_press_the_row(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let (row, switch) = (given.clone(), given.clone());
        let toggle = Toggle::new("on", "开着", false).bare().on_change(move |on, _, _| switch.add(format!("switch {on}")));
        Entry::new("timer", "计时器").note("倒计时").after(toggle).on_press(move |_, _| row.add("row".to_owned()))
    });
    cx.press(Role::Button, "计时器");
    assert_eq!(log.take(), ["row"]);
    cx.press(Role::Switch, "开着");
    assert_eq!(log.take(), ["switch true"]);
}
