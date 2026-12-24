use app_kit::{Opt, choice::Choice};
use gpui::{App, AppContext, SharedString, Window};

use super::{State, say, state};

fn sizes(cx: &App) -> Vec<Opt> {
    vec![Opt::new("s", say(cx, "小", "Small")), Opt::new("m", say(cx, "中", "Medium")), Opt::new("l", say(cx, "大", "Large"))]
}

fn plans(cx: &App) -> Vec<Opt> {
    vec![
        Opt::new("all", say(cx, "都改掉", "Change all of it")).hint(say(cx, "一次改完，要等一会儿", "Done in one go, takes a while")),
        Opt::new("some", say(cx, "先改一处看看", "Change one place first")).hint(say(cx, "改完给你看，再决定", "Look at it, then decide")),
        Opt::new("none", say(cx, "先不改", "Leave it")),
    ]
}

fn live(name: &'static str, start: &[&'static str], multiple: bool, cards: bool, options: fn(&App) -> Vec<Opt>, cx: &mut App) -> State {
    let picked = cx.new(|_| start.iter().map(|id| SharedString::from(*id)).collect::<Vec<_>>());
    state(name, move |_, cx| {
        let now = picked.read(cx).clone();
        let picked = picked.clone();
        Choice::new("c", say(cx, "选一个", "Choose"), options(cx)).picked(now).multiple(multiple).cards(cards).on_pick(move |picks, _, cx| {
            picked.update(cx, |picked, cx| {
                *picked = picks;
                cx.notify();
            });
        })
    })
}

fn days(cx: &App) -> Vec<Opt> {
    [("1", "周一", "Mon"), ("2", "周二", "Tue"), ("3", "周三", "Wed"), ("4", "周四", "Thu"), ("5", "周五", "Fri"), ("6", "周六", "Sat"), ("7", "周日", "Sun")].map(|(id, zh, en)| Opt::new(id, say(cx, zh, en))).to_vec()
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    vec![
        live("one", &["m"], false, false, sizes, cx),
        live("several", &["1", "3"], true, false, days, cx),
        live("one, cards", &["some"], false, true, plans, cx),
        live("several, cards", &["all", "none"], true, true, plans, cx),
        state("off", |_, cx| Choice::new("c", say(cx, "大小", "Size"), sizes(cx)).picked(["s"]).disabled(true)),
    ]
}
