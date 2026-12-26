use app_kit::{Opt, select::Select};
use gpui::{App, AppContext, SharedString, Window};

use super::{State, say, state};

fn tongues(cx: &App) -> Vec<Opt> {
    let (common, more) = (say(cx, "常用", "Common"), say(cx, "其他", "Others"));
    vec![
        Opt::new("auto", say(cx, "自动识别", "Detect")).icon("sparkles".into()).group(common.clone()),
        Opt::new("zh", "中文").group(common.clone()),
        Opt::new("en", "English").group(common),
        Opt::new("ja", "日本語").hint(say(cx, "日语", "Japanese")).group(more.clone()),
        Opt::new("fr", "Français").hint(say(cx, "法语", "French")).group(more.clone()),
        Opt::new("es", "Español").hint(say(cx, "西班牙语", "Spanish")).group(more),
    ]
}

fn live(name: &'static str, search: bool, cx: &mut App) -> State {
    let value = cx.new(|_| SharedString::from("en"));
    state(name, move |_, cx| {
        let now = value.read(cx).clone();
        let value = value.clone();
        Select::new("s", say(cx, "语言", "Language"), tongues(cx)).value(now).search(search).on_pick(move |id, _, cx| {
            value.update(cx, |value, cx| {
                *value = id;
                cx.notify();
            });
        })
    })
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    vec![live("plain", false, cx), state("nothing chosen", |_, cx| Select::new("s", say(cx, "语言", "Language"), tongues(cx))), live("search", true, cx), state("off", |_, cx| Select::new("s", say(cx, "语言", "Language"), tongues(cx)).value("zh").disabled(true))]
}
