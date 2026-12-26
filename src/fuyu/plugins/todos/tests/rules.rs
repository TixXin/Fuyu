use std::collections::BTreeMap;

use fuyu_contracts_planner::todos::{Add, List, Priority, Range, Update};
use todos::Core;
use todos::book::{Book, New};
use todos::item::{Repeat, RepeatKind};
use todos::repeat::{self, Marks};
use todos::serve::{add, days, listing, update};
use todos::settings::Rules;
use todos::{day, item, syntax};

const TODAY: &str = "2027-01-15";

fn rules() -> Rules {
    Rules { carry_over: true, inline_syntax: true, ..Rules::default() }
}

fn book() -> Book {
    Book { today: TODAY.into(), ..Book::default() }
}

fn put(book: &mut Book, rules: &Rules, title: &str) -> String {
    let typed = syntax::parse(title, &book.today, true);
    let new = New {
        title: typed.title,
        project: typed.project,
        priority: typed.priority,
        date: typed.date,
        repeat: typed.repeat,
        ..New::default()
    };
    book.add(new, rules, &Marks::new(), 1).expect("added")
}

fn titles(list: &[todos::item::Todo]) -> Vec<&str> {
    list.iter().map(|todo| todo.title.as_str()).collect()
}

fn roll(book: &mut Book, rules: &Rules, date: &str) -> Option<String> {
    book.roll(date, rules, &Marks::new(), 2)
}

#[test]
fn dates_count_across_months_and_leap_years() {
    assert_eq!(day::add("2028-02-28", 1), "2028-02-29");
    assert_eq!(day::add("2027-02-28", 1), "2027-03-01");
    assert_eq!(day::add("2027-01-01", -1), "2026-12-31");
    assert_eq!(day::weekday("2027-01-15"), 5);
    assert_eq!(day::between("2027-01-15", "2027-02-15"), 31);
    assert!(!day::valid("2027-02-30"));
    assert!(!day::valid("2027-2-3"));
}

#[test]
fn the_day_starts_at_the_chosen_hour() {
    let noon = day::wall(TODAY, 12, 0, 480).expect("instant");
    let early = day::wall(TODAY, 3, 0, 480).expect("instant");
    assert_eq!(day::logical(noon, 480, 4), TODAY);
    assert_eq!(day::logical(early, 480, 4), "2027-01-14");
    assert_eq!(day::logical(early, 480, 0), TODAY);
    let small_hours = day::instant(TODAY, 1, 30, 4, 480).expect("instant");
    assert_eq!(small_hours, day::wall("2027-01-16", 1, 30, 480).expect("instant"));
}

#[test]
fn marks_in_the_input_are_read_only_beside_other_words() {
    let typed = syntax::parse("写周报 #工作 !1 @明天 @每周", TODAY, true);
    assert_eq!(typed.title, "写周报");
    assert_eq!(typed.project.as_deref(), Some("工作"));
    assert_eq!(typed.priority, Some(Priority::High));
    assert_eq!(typed.date.as_deref(), Some("2027-01-16"));
    assert_eq!(typed.repeat.map(|repeat| repeat.kind), Some(RepeatKind::Weekly));
    assert_eq!(syntax::parse("#工作", TODAY, true).title, "#工作");
    assert_eq!(syntax::parse("!1 @明天", TODAY, true).title, "!1 @明天");
    assert_eq!(syntax::parse("修 #123 的问题", TODAY, true).title, "修 #123 的问题");
    assert_eq!(syntax::parse("看 #工作 群消息", TODAY, true).project, None);
    assert_eq!(syntax::parse("买菜 ！2", TODAY, true).priority, Some(Priority::Medium));
    assert_eq!(syntax::parse("体检 @下周一", TODAY, true).date.as_deref(), Some("2027-01-18"));
    assert_eq!(syntax::parse("续费 @01-01", TODAY, true).date.as_deref(), Some("2028-01-01"));
    assert_eq!(syntax::parse("写周报 !1", TODAY, false).title, "写周报 !1");
}

#[test]
fn a_leading_time_needs_something_after_it() {
    assert_eq!(syntax::leading_time("9:30 站会").map(|found| (found.0, found.1)), Some((9, 30)));
    assert_eq!(syntax::leading_time("09：30-10：00 站会").map(|found| found.2), Some("站会"));
    assert!(syntax::leading_time("9:30").is_none());
    assert!(syntax::leading_time("9:30站会").is_none());
    assert!(syntax::leading_time("24:00 晚安").is_none());
}

#[test]
fn repeats_step_by_their_kind() {
    let marks = Marks::new();
    let next = |from: &str, repeat: Repeat| repeat::next(from, &repeat, &marks).expect("next");
    assert_eq!(next(TODAY, Repeat { interval: Some(3), ..Repeat::of(RepeatKind::Daily) }), "2027-01-18");
    assert_eq!(next(TODAY, Repeat::of(RepeatKind::Workdays)), "2027-01-18");
    assert_eq!(next(TODAY, Repeat { weekdays: vec![1, 3], ..Repeat::of(RepeatKind::Weekly) }), "2027-01-18");
    assert_eq!(next("2027-01-31", Repeat::of(RepeatKind::Monthly)), "2027-02-28");
    assert_eq!(next("2027-02-28", Repeat { month_day: Some(31), ..Repeat::of(RepeatKind::Monthly) }), "2027-03-31");
    assert_eq!(next("2028-02-29", Repeat::of(RepeatKind::Yearly)), "2029-02-28");
}

#[test]
fn workdays_follow_the_holiday_marks() {
    let marks: Marks = BTreeMap::from([("2027-01-18".to_owned(), true), ("2027-01-16".to_owned(), false)]);
    assert_eq!(repeat::next(TODAY, &Repeat::of(RepeatKind::Workdays), &marks).as_deref(), Some("2027-01-16"));
    assert_eq!(repeat::next("2027-01-16", &Repeat::of(RepeatKind::Workdays), &marks).as_deref(), Some("2027-01-19"));
}

#[test]
fn a_finished_repeat_queues_the_next_and_reopening_takes_it_back() {
    let rules = rules();
    let mut book = book();
    let id = put(&mut book, &rules, "浇花 @每天");
    assert!(book.set_completed(&id, true, &Marks::new(), 3));
    assert_eq!(book.later.len(), 1);
    assert_eq!(book.later[0].planned.as_deref(), Some("2027-01-16"));
    book.set_completed(&id, false, &Marks::new(), 4);
    assert!(book.later.is_empty());
}

#[test]
fn a_repeat_goes_on_when_its_day_ends_unchecked() {
    let rules = Rules { carry_over: false, ..rules() };
    let mut book = book();
    put(&mut book, &rules, "浇花 @每天");
    roll(&mut book, &rules, "2027-01-18");
    assert_eq!(titles(&book.live), ["浇花"]);
    assert_eq!(book.live[0].repeat.as_ref().map(|repeat| repeat.kind), Some(RepeatKind::Daily));
}

#[test]
fn a_new_day_records_the_old_one_and_carries_what_is_open() {
    let rules = rules();
    let mut book = book();
    let done = put(&mut book, &rules, "做完的");
    put(&mut book, &rules, "没做完");
    put(&mut book, &rules, "以后 @01-17");
    book.set_completed(&done, true, &Marks::new(), 3);
    assert_eq!(roll(&mut book, &rules, "2027-01-16").as_deref(), Some(TODAY));
    assert_eq!(titles(&book.live), ["没做完"]);
    assert_eq!(book.live[0].carried_from.as_deref(), Some(TODAY));
    assert_eq!(titles(&book.past[TODAY]), ["做完的", "没做完"]);
    roll(&mut book, &rules, "2027-01-17");
    assert_eq!(titles(&book.live), ["以后", "没做完"]);
}

#[test]
fn a_clock_moved_forward_and_back_loses_nothing_and_leaves_no_future_record() {
    let rules = rules();
    let mut book = book();
    let before = put(&mut book, &rules, "拨钟前");
    put(&mut book, &rules, "排在后天 @01-17");
    book.set_completed(&before, true, &Marks::new(), 3);
    roll(&mut book, &rules, "2027-01-18");
    let ahead = put(&mut book, &rules, "拨快时记的");
    book.set_completed(&ahead, true, &Marks::new(), 4);
    roll(&mut book, &rules, "2027-01-19");
    assert_eq!(roll(&mut book, &rules, TODAY), None);
    assert_eq!(book.today, TODAY);
    let mut live = titles(&book.live);
    live.sort_unstable();
    assert_eq!(live, ["拨快时记的", "拨钟前"]);
    assert_eq!(titles(&book.later), ["排在后天"]);
    assert!(book.past.keys().all(|date| date.as_str() < TODAY));
    assert_eq!(roll(&mut book, &rules, "2027-01-16").as_deref(), Some(TODAY));
    assert_eq!(book.past[TODAY].len(), 2);
}

#[test]
fn a_day_back_and_forth_keeps_each_todo_once() {
    let rules = rules();
    let mut book = book();
    put(&mut book, &rules, "一件");
    for date in ["2027-01-16", TODAY, "2027-01-16", TODAY] {
        roll(&mut book, &rules, date);
        assert_eq!(titles(&book.live), ["一件"]);
    }
}

#[test]
fn a_clock_back_does_not_bring_deleted_todos_to_life() {
    let rules = rules();
    let mut book = book();
    let id = put(&mut book, &rules, "删掉的");
    roll(&mut book, &rules, "2027-01-17");
    book.remove(&id);
    roll(&mut book, &rules, TODAY);
    assert!(book.live.is_empty());
}

#[test]
fn a_wildly_wrong_clock_does_not_pull_the_whole_history_into_today() {
    let rules = rules();
    let mut book = book();
    let id = put(&mut book, &rules, "老的一件");
    book.set_completed(&id, true, &Marks::new(), 3);
    roll(&mut book, &rules, "2027-03-20");
    roll(&mut book, &rules, "2000-01-01");
    assert!(book.live.is_empty());
    assert!(book.past.contains_key(TODAY));
}

#[test]
fn old_records_are_dropped_a_day_late_so_a_jump_cannot_wipe_them() {
    let rules = Rules { keep_days: 90, ..rules() };
    let mut book = book();
    put(&mut book, &rules, "一件");
    roll(&mut book, &rules, "2028-01-01");
    assert!(book.past.contains_key(TODAY));
}

#[test]
fn a_repeat_with_weekdays_moves_to_its_first_day() {
    let rules = rules();
    let mut book = book();
    let id = put(&mut book, &rules, "周会");
    let weekly = Repeat { weekdays: vec![1], ..Repeat::of(RepeatKind::Weekly) };
    book.set_repeat(&id, Some(weekly), &Marks::new());
    assert!(book.live.is_empty());
    assert_eq!(book.later[0].planned.as_deref(), Some("2027-01-18"));
}

fn core() -> Core {
    Core { book: book(), rules: rules(), marks: Marks::new(), ready: true, reading: false }
}

#[test]
fn a_source_adding_the_same_thing_again_changes_it() {
    let mut core = core();
    let request = |title: &str| Add {
        title: title.into(),
        source: Some("calendar".into()),
        external_id: Some("7".into()),
        ..Add::default()
    };
    add(&mut core, Add { title: "手动".into(), ..Add::default() }, 1).expect("added");
    let first = add(&mut core, request("开会"), 2).expect("added");
    let second = add(&mut core, request("开评审会"), 3).expect("added");
    assert_eq!(first.id, second.id);
    assert_eq!(second.title, "开评审会");
    assert_eq!(titles(&core.book.live), ["开评审会", "手动"]);
    let found = listing(&core, &List { source: Some("calendar".into()), ..List::default() }).expect("listed");
    assert_eq!(found.todos.len(), 1);
    assert!(listing(&core, &List { external_id: Some("7".into()), ..List::default() }).is_err());
}

#[test]
fn a_scheduled_todo_cannot_be_ticked_and_a_done_one_cannot_move_later() {
    let mut core = core();
    let later =
        add(&mut core, Add { title: "以后".into(), date: Some("2027-01-20".into()), ..Add::default() }, 1).expect("added");
    let done = Update { id: later.id.clone(), completed: Some(true), ..Update::default() };
    assert!(update(&mut core, done, 2).is_err());
    let now = Update { id: later.id, date: Some(TODAY.into()), completed: Some(true), ..Update::default() };
    let ticked = update(&mut core, now, 3).expect("changed");
    assert!(ticked.completed);
    let push = Update { id: ticked.id, date: Some("2027-01-20".into()), ..Update::default() };
    assert!(update(&mut core, push, 4).is_err());
}

#[test]
fn focus_time_is_counted_once() {
    let mut core = core();
    let todo = add(&mut core, Add { title: "读书".into(), ..Add::default() }, 0).expect("added");
    let focus = |minutes| Update { id: todo.id.clone(), add_focus_minutes: Some(minutes), ..Update::default() };
    assert_eq!(update(&mut core, focus(25), 10 * 60_000).expect("changed").focus_minutes, 25);
    assert_eq!(update(&mut core, focus(25), 15 * 60_000).expect("changed").focus_minutes, 30);
    assert!(update(&mut core, focus(601), 16 * 60_000).is_err());
}

#[test]
fn days_count_history_today_and_scheduled() {
    let mut core = core();
    add(&mut core, Add { title: "昨天的".into(), ..Add::default() }, 1).expect("added");
    let rules = core.rules.clone();
    roll(&mut core.book, &rules, "2027-01-16");
    add(&mut core, Add { title: "以后".into(), date: Some("2027-01-20".into()), ..Add::default() }, 2).expect("added");
    let range = Range { from: "2027-01-01".into(), to: "2027-01-31".into() };
    let found: Vec<(String, u32, bool)> =
        days(&core, &range).expect("days").into_iter().map(|day| (day.date, day.total, day.archived)).collect();
    assert_eq!(found, [(TODAY.into(), 1, true), ("2027-01-16".into(), 1, false), ("2027-01-20".into(), 1, false)]);
}

#[test]
fn ticking_through_the_service_queues_the_next_repeat() {
    let mut core = core();
    let id = put(&mut core.book, &rules(), "浇花 @每天");
    let done = Update { id: id.clone(), completed: Some(true), ..Update::default() };
    update(&mut core, done, 5).expect("changed");
    assert_eq!(core.book.later.len(), 1);
}

#[test]
fn a_note_given_with_a_new_todo_is_kept() {
    let mut core = core();
    let request = Add { title: "带备注".into(), note: Some("第一行\n\n第二行".into()), ..Add::default() };
    assert_eq!(add(&mut core, request, 1).expect("added").note.as_deref(), Some("第一行 第二行"));
}

#[test]
fn text_and_repeat_numbers_are_held_to_their_limits() {
    assert_eq!(item::clean_title(&"长".repeat(600)).map(|title| title.chars().count()), Some(500));
    assert_eq!(item::clean_note(&"长".repeat(1_200)).chars().count(), 1_000);
    assert_eq!(item::clean_project(&format!("#{}", "项".repeat(30))).map(|name| name.chars().count()), Some(20));
    let wild = Repeat { interval: Some(9_999), remaining: Some(5_000), ..Repeat::of(RepeatKind::Daily) };
    let held = repeat::normalize(wild);
    assert_eq!((held.interval, held.remaining), (Some(365), Some(999)));
}

#[test]
fn a_tilde_at_the_start_of_the_folder_is_the_home_folder() {
    for (written, folder) in [
        ("~", "/Users/me"),
        ("~/a", "/Users/me/a"),
        ("~\\a\\", "/Users/me/a"),
        ("~abc", "/Users/me/~abc"),
        ("/a", "/a"),
        ("a", "/Users/me/a"),
        ("C:\\a", "C:/a"),
    ] {
        assert_eq!(todos::export::folder(written, "/Users/me/").as_deref(), Some(folder), "{written}");
    }
    assert_eq!(todos::export::folder(" ", "/Users/me"), None);
}
