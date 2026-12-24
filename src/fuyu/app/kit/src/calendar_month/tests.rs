use gpui::{TestAppContext, VisualTestContext};

use super::*;
use crate::testing::{Log, Seen, show};

#[derive(Debug, PartialEq)]
enum Told {
    Pick(String),
    Turn(i16, i8),
}

fn day(text: &str) -> Day {
    Day::parse(text).unwrap()
}

fn picked(text: &str) -> Told {
    Told::Pick(text.to_owned())
}

fn calendar(cx: &mut TestAppContext, set: impl Fn(CalendarMonth) -> CalendarMonth + 'static) -> (Log<Told>, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let (picks, turns) = (given.clone(), given.clone());
        set(CalendarMonth::new("calendar", "日历").today(day("2026-12-24"))).on_pick(move |day, _, _| picks.add(Told::Pick(day.to_string()))).on_turn(move |month, _, _| turns.add(Told::Turn(month.year(), month.month())))
    });
    (log, cx)
}

#[test]
fn a_month_is_forty_two_days_from_the_first_day_of_the_week() {
    let month = Month::new(2026, 12).unwrap();
    let days = |start| month.days(start).map(|day| day.unwrap().to_string());
    let (monday, sunday) = (days(WeekStart::Monday), days(WeekStart::Sunday));
    assert_eq!((monday[0].as_str(), monday[41].as_str()), ("2026-11-30", "2027-01-10"));
    assert_eq!((sunday[0].as_str(), sunday[41].as_str()), ("2026-11-29", "2027-01-09"));
    assert_eq!(day("2027-01-01").week(), 53);
    assert!(Month::new(1, 1).unwrap().days(WeekStart::Sunday)[0].is_none());
    assert!(Month::new(9999, 12).unwrap().days(WeekStart::Monday)[41].is_none());
}

#[test]
fn days_that_do_not_exist_are_refused_and_short_months_hold_the_last_one() {
    assert_eq!(Day::parse("2026-02-29"), None);
    assert_eq!(Day::parse("nothing"), None);
    assert_eq!(Month::new(2026, 13), None);
    assert_eq!(Month::new(2028, 2).unwrap().on(31), day("2028-02-29"));
    assert_eq!(Month::new(2026, 1).unwrap().plus(-1), Month::new(2025, 12));
    assert_eq!(Month::new(9999, 12).unwrap().plus(1), None);
}

#[test]
fn today_follows_the_clock_of_the_zone() {
    let at = 1_798_131_600_000;
    let zone = |hours| TimeZone::fixed(jiff::tz::offset(hours));
    assert_eq!(Day::now(at, &zone(0)), (day("2026-12-24"), 7 * 3_600_000));
    assert_eq!(Day::now(at, &zone(8)), (day("2026-12-25"), 23 * 3_600_000));
}

#[test]
fn keys_walk_the_days() {
    let from = day("2026-12-24");
    let to = |key| moved(key, from, WeekStart::Monday).map(|day| day.to_string());
    assert_eq!(to("left").as_deref(), Some("2026-12-23"));
    assert_eq!(to("down").as_deref(), Some("2026-12-31"));
    assert_eq!(to("home").as_deref(), Some("2026-12-21"));
    assert_eq!(to("end").as_deref(), Some("2026-12-27"));
    assert_eq!(moved("home", from, WeekStart::Sunday), Some(day("2026-12-20")));
    assert_eq!(to("a"), None);
    assert_eq!(moved("right", day("9999-12-31"), WeekStart::Monday), None);
}

#[gpui::test]
fn arrows_cross_into_the_next_month_and_enter_picks(cx: &mut TestAppContext) {
    let (log, cx) = calendar(cx, |made| made);
    cx.keys("tab tab tab down");
    assert_eq!(log.take(), []);
    cx.keys("right");
    assert_eq!(log.take(), [Told::Turn(2027, 1)]);
    assert!(cx.node(Role::Heading, "2027年1月").is_some());
    cx.keys("enter");
    assert_eq!(log.take(), [picked("2027-01-01")]);
}

#[gpui::test]
fn page_keys_and_buttons_turn_the_month(cx: &mut TestAppContext) {
    let (log, cx) = calendar(cx, |made| made.selected(Some(day("2026-12-31"))));
    cx.keys("tab tab tab pagedown pagedown");
    assert_eq!(log.take(), [Told::Turn(2027, 1), Told::Turn(2027, 2)]);
    cx.keys("shift-pageup space");
    assert_eq!(log.take(), [Told::Turn(2026, 2), picked("2026-02-28")]);
    cx.press(Role::Button, "上个月");
    assert_eq!(log.take(), [Told::Turn(2026, 1)]);
    cx.press(Role::Button, "今天");
    assert_eq!(log.take(), [Told::Turn(2026, 12)]);
    assert!(cx.node(Role::Button, "今天").is_none());
}

#[gpui::test]
fn a_press_on_a_day_of_another_month_picks_it_and_turns(cx: &mut TestAppContext) {
    let (log, cx) = calendar(cx, |made| made.selected(Some(day("2026-12-24"))));
    assert_eq!(cx.need(Role::GridCell, "12月24日 星期四，今天").is_selected(), Some(true));
    cx.press(Role::GridCell, "1月2日 星期六");
    assert_eq!(log.take(), [Told::Turn(2027, 1), picked("2027-01-02")]);
}

#[gpui::test]
fn days_outside_the_limits_cannot_be_picked(cx: &mut TestAppContext) {
    let (log, cx) = calendar(cx, |made| made.between(Some(day("2026-12-10")), Some(day("2027-01-05"))));
    cx.press(Role::GridCell, "12月9日 星期三");
    cx.press(Role::Button, "上个月");
    assert_eq!(log.take(), []);
    cx.press(Role::Button, "下个月");
    cx.wait(1_000);
    cx.press(Role::Button, "下个月");
    assert_eq!(log.take(), [Told::Turn(2027, 1)]);
}

#[gpui::test]
fn a_day_is_read_with_everything_on_it(cx: &mut TestAppContext) {
    let (_, cx) = calendar(cx, |made| made.weeks(true).notes([DayNote::new(day("2026-12-25"), "圣诞节").mark(DayMark::Rest).dots([Tone::Accent.into()]).hint("一件事")]));
    assert!(cx.node(Role::GridCell, "12月25日 星期五，放假，圣诞节，一件事").is_some());
    assert!(cx.node(Role::RowHeader, "第 52 周").is_some());
    assert_eq!(cx.nodes().iter().filter(|node| node.role() == Role::GridCell).count(), 42);
}

#[gpui::test]
fn a_new_month_from_outside_is_shown_without_an_event(cx: &mut TestAppContext) {
    let month = std::rc::Rc::new(std::cell::Cell::new(Month::new(2026, 12).unwrap()));
    let given = std::rc::Rc::clone(&month);
    let (log, cx) = calendar(cx, move |made| made.month(given.get()));
    cx.press(Role::Button, "下个月");
    assert_eq!(log.take(), [Told::Turn(2027, 1)]);
    month.set(Month::new(2026, 6).unwrap());
    assert!(cx.node(Role::Heading, "2026年6月").is_some());
    assert_eq!(log.take(), []);
}
