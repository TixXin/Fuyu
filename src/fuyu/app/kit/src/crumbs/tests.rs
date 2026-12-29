use gpui::TestAppContext;

use super::*;
use crate::testing::{Log, Seen, show};

#[gpui::test]
fn a_press_on_a_level_above_goes_there(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        Crumbs::new("trail", "位置").crumb("home", "设置").crumb("plugins", "核心插件").crumb("timer", "计时器").on_pick(move |id, _, _| log.add(id.to_string()))
    });
    cx.press(Role::Link, "核心插件");
    cx.press(Role::Link, "设置");
    assert_eq!(log.take(), ["plugins", "home"]);
}

#[gpui::test]
fn repeated_crumb_ids_render_independently(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        Crumbs::new("trail", "位置").crumb("home", "设置").crumb("home", "浮屿").crumb("look", "外观").on_pick(move |id, _, _| log.add(id.to_string()))
    });
    cx.press(Role::Link, "浮屿");
    cx.press(Role::Link, "设置");
    assert_eq!(log.take(), ["home", "home"]);
}
