use app_kit::{Size, Tone, button::{Button, ButtonStyle}, input::draw, text::Text, timeline::{Moment, Timeline, TimelineSpec}};
use gpui::{App, AppContext, IntoElement, Window};

use super::{State, now, say, state};

const MINUTE: u64 = 60_000;

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let start = now(cx);
    let day = 24 * 60 * MINUTE;
    let place = |zh, en| {
        let words = say(cx, zh, en);
        draw(move |_, _| Text::plain("place", words.clone()).into_any_element())
    };
    let join = say(cx, "加入", "Join");
    let notes = say(cx, "带上合同和上次的报价单，还有改过的计划。", "Bring the contract, the last quote and the revised plan.");
    let morning = Moment { until: Some(start - 40 * MINUTE), meta: vec![place("线上", "Online")], ..Moment::new("standup", start - 60 * MINUTE, say(cx, "晨会", "Stand-up")) };
    let going = Moment { until: Some(start + 25 * MINUTE), meta: vec![place("二楼会议室", "Room 2")], buttons: vec![draw(move |_, _| Button::new("join", join.clone()).size(Size::S).style(ButtonStyle::Primary).into_any_element())], presses: true, ..Moment::new("review", start - 20 * MINUTE, say(cx, "评审新的收起样子，要留半小时答疑，名字长了可以占两行再省略", "Review the new collapsed looks, with half an hour for questions, up to two lines and then cut")) };
    let folded = Moment { until: Some(start + 90 * MINUTE), tone: Tone::Good, meta: vec![place("工作", "Work")], inside: Some(draw(move |_, _| Text::plain("notes", notes.clone()).size(Size::S).paint(Tone::Dim).into_any_element())), ..Moment::new("client", start + 40 * MINUTE, say(cx, "见客户", "Meet the client")) };
    let birthday = Moment { all_day: true, until: Some(start + 2 * day), tone: Tone::Warn, ..Moment::new("birthday", start + day, say(cx, "小林生日", "Lin's birthday")) };
    let call = Moment { until: Some(start + day + 30 * MINUTE), presses: true, ..Moment::new("call", start + day, say(cx, "电话会", "Call")) };
    let far = Moment::new("trip", start + 3 * day, say(cx, "出发", "Leave"));
    let agenda = cx.new(|cx| Timeline::new(TimelineSpec { name: say(cx, "日程", "Agenda"), moments: vec![morning.clone(), going, folded, birthday, call, far], tallest: Some(560.0), ..TimelineSpec::default() }, cx));
    let steps = vec![morning, Moment::new("push", start - 10 * MINUTE, say(cx, "推上去了", "Pushed")), Moment { tone: Tone::Danger, ..Moment::new("fail", start - 5 * MINUTE, say(cx, "检查没过", "Checks failed")) }];
    let plain = cx.new(|cx| Timeline::new(TimelineSpec { name: say(cx, "经过", "History"), moments: steps, days: false, now: false, tallest: Some(200.0), ..TimelineSpec::default() }, cx));
    let none = cx.new(|cx| Timeline::new(TimelineSpec { name: say(cx, "空的", "Empty"), ..TimelineSpec::default() }, cx));
    vec![state("days, now, one going on", move |_, _| agenda.clone()), state("no days and no line for now", move |_, _| plain.clone()), state("nothing", move |_, _| none.clone())]
}
