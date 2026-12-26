use std::cell::RefCell;

use gpui::{AppContext, Entity, TestAppContext, VisualTestContext};

use super::*;
use crate::testing::{Log, Seen, show};

const HOUR: u64 = 3_600_000;
const DAY: u64 = 24 * HOUR;
const BASE: u64 = 20_000 * DAY;

fn moment(id: &'static str, from: u64, hours: u64) -> Moment {
    Moment { until: Some(BASE + from * HOUR + hours * HOUR), presses: true, ..Moment::new(id, BASE + from * HOUR, id) }
}

fn drawn(cx: &mut TestAppContext, make: impl Fn(u64) -> TimelineSpec + 'static) -> (Entity<Timeline>, Log<TimelineEvent>, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let made = Rc::new(RefCell::new(None));
    let kept = Rc::clone(&made);
    let cx = show(cx, move |_, cx| {
        let timeline = kept
            .borrow_mut()
            .get_or_insert_with(|| {
                let spec = make(now_ms(cx));
                let timeline = cx.new(|cx| Timeline::new(spec, cx));
                let log = given.clone();
                cx.subscribe(&timeline, move |_, event: &TimelineEvent, _| log.add(event.clone())).detach();
                timeline
            })
            .clone();
        div().w(px(360.0)).h(px(300.0)).child(timeline)
    });
    cx.redraw();
    let timeline = made.borrow().clone().expect("the timeline was drawn");
    (timeline, log, cx)
}

#[test]
fn the_line_for_now_goes_after_what_has_begun() {
    let all = [moment("late", 15, 1), moment("early", 9, 1), Moment { all_day: true, ..moment("day", 0, 24) }];
    let at = |hour: u64, days: bool| lay(&all, BASE + hour * HOUR, days, true, &TimeZone::UTC);
    let day = Item::Day(BASE);
    assert_eq!(at(10, true), [day, Item::Moment(2), Item::Moment(1), Item::Now, Item::Moment(0)]);
    assert_eq!(at(1, true), [day, Item::Moment(2), Item::Now, Item::Moment(1), Item::Moment(0)]);
    assert_eq!(at(23, true), [day, Item::Moment(2), Item::Moment(1), Item::Moment(0), Item::Now]);
    assert_eq!(at(30, true), [day, Item::Moment(2), Item::Moment(1), Item::Moment(0)]);
    assert_eq!(at(10, false), [Item::Moment(2), Item::Moment(1), Item::Now, Item::Moment(0)]);
    assert!(lay(&[], BASE, true, true, &TimeZone::UTC).is_empty());
}

#[test]
fn each_day_gets_a_heading_and_now_stays_in_today() {
    let all = [moment("today", 9, 1), moment("next", 33, 1), moment("after", 57, 1)];
    assert_eq!(lay(&all, BASE + 12 * HOUR, true, true, &TimeZone::UTC), [Item::Day(BASE + 9 * HOUR), Item::Moment(0), Item::Now, Item::Day(BASE + 33 * HOUR), Item::Moment(1), Item::Day(BASE + 57 * HOUR), Item::Moment(2)]);
    assert_eq!(lay(&all[1..], BASE + 12 * HOUR, true, true, &TimeZone::UTC), [Item::Day(BASE + 33 * HOUR), Item::Moment(0), Item::Day(BASE + 57 * HOUR), Item::Moment(1)]);
    assert!(!lay(&all, BASE + 12 * HOUR, true, false, &TimeZone::UTC).contains(&Item::Now));
}

#[test]
fn what_is_over_going_on_and_ahead_is_told_apart() {
    let one = moment("one", 9, 1);
    let at = |minutes: u64| stage(&one, BASE + 9 * HOUR + minutes * 60_000);
    assert_eq!([at(0), at(59), at(60)], [Stage::GoingOn, Stage::GoingOn, Stage::Over]);
    assert_eq!(stage(&one, BASE), Stage::Ahead);
    assert_eq!(stage(&Moment { until: None, ..one }, BASE + 9 * HOUR), Stage::Over);
}

#[test]
fn it_wakes_for_the_next_change_or_the_next_minute() {
    let one = Moment::new("one", BASE + 90_500, "one");
    assert_eq!(wait(std::slice::from_ref(&one), BASE + 10_000), std::time::Duration::from_secs(50));
    assert_eq!(wait(&[one], BASE + 60_000), std::time::Duration::from_millis(30_500));
}

#[gpui::test]
fn now_moves_by_itself(cx: &mut TestAppContext) {
    let (timeline, _, cx) = drawn(cx, |now| TimelineSpec { name: "日程".into(), moments: vec![Moment::new("soon", now + 90_000, "开会")], days: false, ..TimelineSpec::default() });
    let items = |cx: &mut VisualTestContext| cx.update(|_, cx| timeline.read(cx).items.clone());
    assert_eq!(items(cx), [Item::Now, Item::Moment(0)]);
    for _ in 0..4 {
        cx.wait(60_000);
    }
    assert_eq!(items(cx), [Item::Moment(0), Item::Now]);
}

#[gpui::test]
fn keys_walk_open_and_press(cx: &mut TestAppContext) {
    let (timeline, log, cx) = drawn(cx, |now| {
        let inside: Draw = Rc::new(|_, _| div().child("带上合同").into_any_element());
        let first = Moment { inside: Some(inside), ..Moment::new("first", now + HOUR, "开会") };
        let second = Moment { presses: true, ..Moment::new("second", now + 2 * HOUR, "吃饭") };
        TimelineSpec { name: "日程".into(), moments: vec![second, first], days: false, ..TimelineSpec::default() }
    });
    cx.update(|window, cx| window.focus(&timeline.focus_handle(cx), cx));
    cx.keys("down right left enter down enter");
    let open = |open: bool| TimelineEvent::Open { id: "first".into(), open };
    assert_eq!(log.take(), [open(true), open(false), open(true), TimelineEvent::Press("second".into())]);
}

#[gpui::test]
fn it_opens_at_now(cx: &mut TestAppContext) {
    let (_, _, cx) = drawn(cx, |now| TimelineSpec { name: "日程".into(), moments: (0..80).map(|at| Moment::new(format!("m{at}"), now - 40 * 60_000 + at * 60_000, format!("第 {at} 件"))).collect(), days: false, ..TimelineSpec::default() });
    assert!(cx.nodes().iter().any(|node| node.role() == Role::Time), "the line for now is on screen");
}

#[gpui::test]
fn what_fits_is_never_scrolled_away(cx: &mut TestAppContext) {
    let (_, _, cx) = drawn(cx, |now| TimelineSpec { name: "日程".into(), moments: (0..5).map(|at| Moment::new(format!("m{at}"), now - 3 * 60_000 + at * 120_000, format!("第 {at} 件"))).collect(), days: false, tallest: Some(280.0), ..TimelineSpec::default() });
    for _ in 0..3 {
        cx.redraw();
    }
    assert!(cx.nodes().iter().any(|node| node.label().is_some_and(|label| label.contains("第 0 件"))));
}

#[gpui::test]
fn new_moments_leave_the_reader_where_they_were(cx: &mut TestAppContext) {
    let day = |ids: std::ops::Range<u64>| TimelineSpec { name: "日程".into(), moments: ids.map(|at| Moment::new(format!("m{at}"), BASE + at * HOUR, format!("第 {at} 件"))).collect(), ..TimelineSpec::default() };
    let (timeline, _, cx) = drawn(cx, move |_| day(40..120));
    let top = |cx: &mut VisualTestContext| {
        cx.redraw();
        cx.update(|_, cx| {
            let timeline = timeline.read(cx);
            let top = timeline.state.logical_scroll_top();
            let id = timeline.items[top.item_ix..].iter().find_map(|item| if let Item::Moment(at) = item { Some(timeline.spec.moments[*at].id.to_string()) } else { None });
            (id.expect("a moment is below"), top.offset_in_item)
        })
    };
    let give = |spec: TimelineSpec, cx: &mut VisualTestContext| cx.update(|_, cx| timeline.update(cx, |timeline, cx| timeline.respec(spec, cx)));
    let scroll = |item_ix, offset: f32, cx: &mut VisualTestContext| cx.update(|_, cx| timeline.read(cx).state.scroll_to(ListOffset { item_ix, offset_in_item: px(offset) }));

    scroll(30, 5.0, cx);
    let before = top(cx);
    assert_eq!(before.1, px(5.0));
    give(day(40..121), cx);
    assert_eq!(top(cx), before);
    give(day(0..121), cx);
    give(day(0..122), cx);
    assert_eq!(top(cx), before);

    let gone: u64 = before.0[1..].parse().expect("a number");
    give(day(gone + 1..122), cx);
    assert_eq!(top(cx).0, format!("m{}", gone + 1));
    give(day(0..122), cx);
    scroll(0, 0.0, cx);
    give(day(0..123), cx);
    assert_eq!(top(cx), ("m0".to_owned(), px(0.0)));
}
