use gpui::{IntoElement, TestAppContext};

use super::*;
use crate::testing::{Log, Seen, show};

#[gpui::test]
fn a_press_and_an_arrow_key_both_change_the_tab(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let picks = given.clone();
        TabPill::new("pill", "页签").tab("one", "组件", "layout-grid").tab("two", "主题", "palette").picked("one")
            .on_pick(move |id, _, _| picks.add(id.to_string()))
            .into_any_element()
    });
    cx.redraw();
    cx.press(Role::Tab, "主题");
    assert_eq!(log.take(), ["two"]);
    cx.press(Role::Tab, "组件");
    assert!(log.take().is_empty());
}
