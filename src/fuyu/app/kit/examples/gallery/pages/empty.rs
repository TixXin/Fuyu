use app_kit::{button::Button, empty::{Empty, EmptyKind}};
use gpui::{App, Window};

use super::{State, say, state};

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![
        state("nothing", |_, cx| Empty::new("e", EmptyKind::Nothing, say(cx, "还没有计时", "No timers yet")).hint(say(cx, "在上面写个时长，按回车就开始", "Type a length above and press Enter")).action(Button::new("add", say(cx, "加一个", "Add one")).icon("plus"))),
        state("no match", |_, _| Empty::new("e", EmptyKind::NoMatch, "")),
        state("loading", |_, _| Empty::new("e", EmptyKind::Loading, "")),
        state("loading, bones", |_, _| Empty::new("e", EmptyKind::Loading, "").rows(3)),
        state("failed", |_, cx| Empty::new("e", EmptyKind::Failed, say(cx, "没连上 GitHub", "Could not reach GitHub")).hint(say(cx, "看看网络，或者过一会儿再试", "Check the network or try again later")).action(Button::new("again", say(cx, "重试", "Try again")))),
        state("denied", |_, cx| Empty::new("e", EmptyKind::Denied, say(cx, "没有读日历的权限", "No access to the calendar")).action(Button::new("open", say(cx, "打开系统设置", "Open system settings")))),
    ]
}
