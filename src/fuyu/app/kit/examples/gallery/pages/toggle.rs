use app_kit::toggle::Toggle;
use gpui::{App, AppContext, Window};

use super::{State, say, state};

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let on = cx.new(|_| true);
    vec![
        state("works", move |_, cx| {
            let (value, on) = (*on.read(cx), on.clone());
            Toggle::new("t", say(cx, "到点响一声", "Ring when done"), value).hint(say(cx, "静音时不响", "Stays quiet when muted")).on_change(move |value, _, cx| {
                on.update(cx, |on, cx| {
                    *on = value;
                    cx.notify();
                });
            })
        }),
        state("off", |_, cx| Toggle::new("t", say(cx, "开机启动", "Start with the system"), false)),
        state("blocked", |_, cx| Toggle::new("t", say(cx, "全屏时隐藏", "Hide in full screen"), true).disabled(true)),
        state("long words", |_, cx| Toggle::new("t", say(cx, "接上外接屏幕以后把浮屿挪到主屏幕中间，拔掉再挪回来", "Move Fuyu to the middle of the main display when another display is connected, and back after"), true)),
    ]
}
