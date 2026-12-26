use app_kit::{crumbs::Crumbs, unit};
use gpui::{App, AppContext, ParentElement, Styled, Window, div};

use super::{State, say, state};

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let depth = cx.new(|_| 3_usize);
    let trail = |depth: usize, cx: &App| {
        let levels = [("home", say(cx, "设置", "Settings")), ("plugins", say(cx, "核心插件", "Core plugins")), ("timer", say(cx, "计时器", "Timer"))];
        levels.into_iter().take(depth).fold(Crumbs::new("trail", say(cx, "位置", "Where you are")), |made, (id, label)| made.crumb(id, label))
    };
    vec![
        state("three levels, a press goes up", move |_, cx| {
            let (now, depth) = (*depth.read(cx), depth.clone());
            let made = trail(now, cx).on_pick(move |id, _, cx| {
                depth.update(cx, |depth, cx| {
                    *depth = if id == "home" { 1 } else { 2 };
                    cx.notify();
                });
            });
            div().flex().child(made)
        }),
        state("little room", move |_, cx| div().w(unit(150.0)).flex().overflow_hidden().child(trail(3, cx))),
    ]
}
