use app_kit::strip::{Strip, StripButton, StripSlot};
use gpui::{App, AppContext, Window};

use super::{State, say, state};

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let presses = cx.new(|_| 0_u32);
    vec![
        state("icons and places held for later", move |_, cx| {
            let (count, presses) = (*presses.read(cx), presses.clone());
            let search = StripButton::icon("search", say(cx, "搜索", "Search"), "search").tip(format!("{} · {count}", say(cx, "按过几次", "Pressed"))).on_press(move |_, cx| {
                presses.update(cx, |count, cx| {
                    *count += 1;
                    cx.notify();
                });
            });
            Strip::new().left(search).left(StripSlot).left(StripSlot).right(StripSlot)
        }),
        state("one on its way to the other end", |_, cx| {
            let bell = say(cx, "提醒", "Alerts");
            let made = |id: &'static str| StripButton::icon(id, bell.clone(), "bell");
            Strip::new().left(StripSlot).left(StripSlot).right(StripSlot).right(StripSlot).roaming(0.38, [made("from"), made("to")])
        }),
    ]
}
