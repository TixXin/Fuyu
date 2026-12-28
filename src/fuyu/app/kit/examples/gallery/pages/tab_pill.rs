use app_kit::tab_pill::TabPill;
use gpui::{App, AppContext, SharedString, Window};

use super::{State, say, state};

fn live(name: &'static str, icons: bool, words: bool, cx: &mut App) -> State {
    let picked = cx.new(|_| SharedString::from("parts"));
    state(name, move |_, cx| {
        let now = picked.read(cx).clone();
        let picked = picked.clone();
        TabPill::new("pill", say(cx, "页签", "Sections"))
            .tab("parts", say(cx, "组件", "Widgets"), "layout-grid")
            .tab("themes", say(cx, "主题", "Themes"), "palette")
            .tab("more", say(cx, "更多", "More"), "settings")
            .picked(now)
            .icons(icons)
            .words(words)
            .on_pick(move |id, _, cx| {
                picked.update(cx, |picked, cx| {
                    *picked = id;
                    cx.notify();
                });
            })
    })
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    vec![live("icons and words", true, true, cx), live("words only", false, true, cx), live("icons only", true, false, cx)]
}
