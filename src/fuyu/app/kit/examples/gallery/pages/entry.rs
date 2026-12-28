use app_kit::{Tone, entry::{Entry, Shape}, toggle::Toggle};
use gpui::{App, Window};

use super::{State, say, state};

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![
        state("with a switch, the row can be pressed", |_, cx| {
            let name = say(cx, "计时器", "Timer");
            Entry::new("timer", name.clone()).icon("timer").note(say(cx, "倒计时、番茄钟和秒表", "Countdowns, focus sessions and a stopwatch")).after(Toggle::new("on", name, true).bare()).on_press(|_, _| {})
        }),
        state("in trouble, nothing to press", |_, cx| {
            Entry::new("weather", say(cx, "天气", "Weather")).icon("cloud-sun").note(say(cx, "今天和明后天的天气", "The weather today and the days after")).badge(say(cx, "Node 插件", "Node plugin"), Tone::Dim).badge(say(cx, "打不开", "Does not start"), Tone::Danger)
        }),
            state("compact, one line, picked", |_, cx| {
            Entry::new("clock", say(cx, "世界时钟", "World clock")).shape(Shape::Compact).selected(true).icon("clock").on_press(|_, _| {})
        }),
        state("a tile with two lines of note", |_, cx| {
            let name = say(cx, "剪贴板历史", "Clipboard history");
            Entry::new("clipboard", name.clone()).shape(Shape::Tile).icon("clipboard").note(say(cx, "记下复制过的文字、图片和文件，随时搜出来再用", "Keeps the text, pictures and files you copied, ready to search and reuse")).after(Toggle::new("on", name, true).bare()).on_press(|_, _| {})
        }),
    ]
}
