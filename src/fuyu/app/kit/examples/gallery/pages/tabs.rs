use app_kit::tabs::{Tab, Tabs};
use gpui::{App, AppContext, SharedString, Window};

use super::{State, say, state};

fn live(name: &'static str, count: usize, cx: &mut App) -> State {
    let active = cx.new(|_| SharedString::from("timer"));
    state(name, move |_, cx| {
        let now = active.read(cx).clone();
        let active = active.clone();
        let all = [
            Tab::new("timer", say(cx, "倒计时", "Timer")).count(2),
            Tab::new("watch", say(cx, "秒表", "Stopwatch")),
            Tab::new("alarm", say(cx, "闹钟", "Alarms")).dot(true),
            Tab::new("focus", say(cx, "番茄钟", "Focus")),
            Tab::new("world", say(cx, "世界时钟", "World clock")),
            Tab::new("days", say(cx, "倒数日", "Days left")).count(120),
        ];
        Tabs::new("t", say(cx, "计时", "Time"), all.into_iter().take(count), now).on_pick(move |id, _, cx| {
            active.update(cx, |active, cx| {
                *active = id;
                cx.notify();
            });
        })
    })
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    vec![live("fits", 3, cx), live("too many", 6, cx)]
}
