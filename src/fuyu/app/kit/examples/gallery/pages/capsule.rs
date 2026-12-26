use app_kit::capsule::Capsule;
use gpui::{App, AppContext, ParentElement, SharedString, Styled, Window, div};

use super::{State, say, state};

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let picked = cx.new(|_| SharedString::from("menu"));
    vec![state("three ways to look at a list", move |_, cx| {
        let (now, picked) = (picked.read(cx).clone(), picked.clone());
        let made = Capsule::new("capsule", say(cx, "侧栏", "Sidebar"))
            .option("menu", say(cx, "菜单", "Menu"), "menu")
            .option("search", say(cx, "搜索", "Search"), "search")
            .option("changed", say(cx, "改过的设置", "Changed settings"), "pencil-line")
            .picked(now)
            .on_pick(move |id, _, cx| {
                picked.update(cx, |picked, cx| {
                    *picked = id;
                    cx.notify();
                });
            });
        div().flex().child(made)
    })]
}
