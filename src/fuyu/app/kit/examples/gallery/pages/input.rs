use app_kit::{Tone, badge::{Badge, BadgeKind}, icon::Icon, input::{Input, InputKind, InputSpec, Limits, draw}};
use gpui::{App, AppContext, IntoElement, Window};

use super::{State, say, state};

fn field(name: &'static str, spec: InputSpec, window: &mut Window, cx: &mut App) -> State {
    let input = cx.new(|cx| Input::new(spec, window, cx));
    state(name, move |_, _| input.clone())
}

pub fn states(window: &mut Window, cx: &mut App) -> Vec<State> {
    let name = say(cx, "搜索", "Search");
    let look = draw(|_, _| Icon::new("search").paint(Tone::Dim).into_any_element());
    let key = draw(|_, _| Badge::new(BadgeKind::Key("Ctrl+K".into())).into_any_element());
    let hour = InputSpec { name: say(cx, "几点", "Time"), kind: InputKind::Time, value: "08:30".into(), ..InputSpec::default() };
    let number = InputSpec { name: say(cx, "分钟", "Minutes"), kind: InputKind::Number, value: "25".into(), limits: Limits { min: 1.0, max: 60.0, step: 1.0 }, ..InputSpec::default() };
    let secret = InputSpec { name: say(cx, "口令", "Password"), kind: InputKind::Password, value: "abcdef".into(), ..InputSpec::default() };
    let off = InputSpec { name: name.clone(), value: say(cx, "不能改", "Cannot be changed"), disabled: true, ..InputSpec::default() };
    let filled = InputSpec { name: name.clone(), value: say(cx, "喝水 25 分钟", "Tea 25 minutes"), ..InputSpec::default() };
    vec![
        field("empty", InputSpec { name: name.clone(), placeholder: say(cx, "搜应用、文件、命令", "Apps, files, commands"), before: Some(look), after: Some(key), ..InputSpec::default() }, window, cx),
        field("filled", filled, window, cx),
        field("number", number, window, cx),
        field("time", hour, window, cx),
        field("password", secret, window, cx),
        field("off", off, window, cx),
    ]
}
