use gpui::{AppContext, TestAppContext};

use super::*;
use crate::testing::{Log, Seen, show};

#[gpui::test]
fn the_nav_says_what_was_picked_and_skips_a_folded_group(cx: &mut TestAppContext) {
    let log = Log::default();
    let heard = log.clone();
    let state = cx.update(|cx| {
        let state = cx.new(|cx| NavState::new("home", cx));
        cx.subscribe(&state, move |_, picked: &NavPicked, _| heard.add(picked.0.to_string())).detach();
        state
    });
    let cx = show(cx, move |_, _| {
        SideNav::new("nav", &state)
            .section(NavSection::new([NavItem::new("home", "首页"), NavItem::new("look", "外观")]))
            .section(NavSection::new([NavItem::new("timer", "计时器")]).titled("核心插件"))
            .foot(NavItem::new("about", "关于"))
    });
    cx.press(Role::Tab, "外观");
    assert_eq!(log.take(), ["look"]);
    cx.keys("tab down down");
    assert_eq!(log.take(), ["timer", "about"]);
    cx.press(Role::Button, "核心插件");
    cx.keys("up");
    assert_eq!(log.take(), ["look"]);
}
