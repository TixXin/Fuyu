use gpui::TestAppContext;

use super::*;
use crate::testing::{Log, Seen, show};

#[gpui::test]
fn a_capsule_is_picked_from_with_the_mouse_and_the_arrows(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        Capsule::new("panels", "侧栏").option("menu", "菜单", "menu").option("search", "搜索", "search").picked("menu").on_pick(move |id, _, _| log.add(id.to_string()))
    });
    cx.press(Role::Tab, "搜索");
    assert_eq!(log.take(), ["search"]);
    cx.keys("tab right left");
    assert_eq!(log.take(), ["search"]);
}
