use countdown::day;
use countdown::lunar::{self, LunarDate};
use countdown::model::{
    BarTarget, Book, Calendar, CountdownItem, DraftError, DraftInput, Kind, MAX_ITEMS, PastMode, Reading, Reminded,
    RepeatRule, Settings, SortOrder, bar_item, effective_date, enforce_invariants, page_view, read_item, sample_items,
    years_since,
};
use countdown::remind::{self, DueKind};

fn item(id: &str, date: &str) -> CountdownItem {
    CountdownItem {
        id: id.into(),
        title: id.into(),
        date: date.into(),
        calendar: Calendar::Solar,
        lunar: None,
        pinned: false,
        kind: Kind::Countdown,
        repeat: false,
        repeat_rule: None,
        bg_path: None,
        bg_rev: None,
    }
}

fn monthly(date: &str) -> CountdownItem {
    let mut entry = item("month", date);
    entry.repeat_rule = Some(RepeatRule::Month);
    entry
}

fn weekly(weekdays: Vec<u8>, date: &str) -> CountdownItem {
    let mut entry = item("week", date);
    entry.repeat_rule = Some(RepeatRule::Week { weekdays });
    entry
}

#[test]
fn civil_date_and_leap_year_math() {
    assert_eq!(day::month_len(2024, 2), 29);
    assert_eq!(day::month_len(2026, 2), 28);
    assert_eq!(day::month_len(2000, 2), 29);
    assert_eq!(day::month_len(2100, 2), 28);
    assert!(day::valid("2028-02-29"));
    assert!(!day::valid("2027-02-29"));
    assert!(!day::valid("2027-13-01"));
    assert_eq!(day::between("2026-11-19", "2026-12-01"), 12);
    assert_eq!(day::between("2026-11-19", "2026-11-16"), -3);
    assert_eq!(day::add("2026-12-30", 5), "2027-01-04");
    assert_eq!(day::weekday_sun0("2026-12-25"), 5);
    assert_eq!(day::weekday_sun0("2026-12-27"), 0);
    assert_eq!(day::sun0_to_mon1(0), 7);
    assert_eq!(day::mon1_to_sun0(7), 0);
    assert_eq!(day::clock("09:30"), Some((9, 30)));
    assert_eq!(day::clock("25:00"), None);
}

#[test]
fn lunar_conversion_leap_months_and_formatting() {
    let mid_autumn = lunar::solar_to_lunar("1995-09-09").expect("lunar");
    assert_eq!(mid_autumn, LunarDate { year: 1995, month: 8, day: 15, leap: false });
    assert_eq!(lunar::lunar_to_solar(2026, 8, 15, false, true).as_deref(), Some("2026-09-25"));
    assert_eq!(lunar::lunar_to_solar(2027, 8, 15, false, true).as_deref(), Some("2027-09-15"));

    assert_eq!(lunar::leap_month(2025), 6);
    assert_eq!(lunar::leap_month(2026), 0);
    assert_eq!(lunar::lunar_to_solar(2025, 6, 5, true, true).as_deref(), Some("2025-07-29"));
    assert_eq!(lunar::lunar_to_solar(2026, 6, 5, true, true), None);
    assert_eq!(lunar::lunar_to_solar(2026, 6, 5, true, false).as_deref(), Some("2026-07-18"));

    assert_eq!(lunar::solar_to_lunar("1899-12-31"), None);
    assert_eq!(lunar::lunar_to_solar(2101, 1, 1, false, false), None);

    assert_eq!(lunar::format_date(mid_autumn, true, false), "农历八月十五");
    assert_eq!(lunar::format_date(mid_autumn, true, true), "农历1995年八月十五");
    assert_eq!(lunar::format_date(mid_autumn, false, false), "Lunar 08-15");
    assert_eq!(lunar::format_date(mid_autumn, false, true), "Lunar 1995-08-15");
    let leap = LunarDate { year: 2025, month: 6, day: 5, leap: true };
    assert_eq!(lunar::format_date(leap, true, false), "农历闰六月初五");
    assert_eq!(lunar::format_date(leap, false, false), "Lunar Leap 06-05");
}

#[test]
fn readings_for_countdown_anniversary_and_yearly_repeat() {
    let today = "2026-11-19";
    assert_eq!(read_item(&item("a", "2026-12-01"), today), Reading::Left(12));
    assert_eq!(read_item(&item("a", "2026-11-19"), today), Reading::Today);
    assert_eq!(read_item(&item("a", "2026-11-16"), today), Reading::Past(3));

    let mut anniv = item("a", "2026-11-19");
    anniv.kind = Kind::Anniversary;
    assert_eq!(read_item(&anniv, today), Reading::Day(1));
    anniv.date = "2024-01-30".into();
    assert_eq!(read_item(&anniv, today), Reading::Day(1025));
    anniv.date = "2026-12-20".into();
    assert_eq!(read_item(&anniv, today), Reading::Left(31));

    let mut yearly = item("b", "1990-11-25");
    yearly.repeat = true;
    assert_eq!(read_item(&yearly, today), Reading::Left(6));
    yearly.date = "1990-11-19".into();
    assert_eq!(read_item(&yearly, today), Reading::Today);
    yearly.date = "1990-03-01".into();
    assert_eq!(effective_date(&yearly, today), "2027-03-01");
    yearly.date = "2024-02-29".into();
    assert_eq!(effective_date(&yearly, today), "2027-02-28");
    yearly.date = "2028-02-29".into();
    assert_eq!(effective_date(&yearly, today), "2028-02-29");
}

#[test]
fn monthly_short_month_fallback_and_return_to_original_day() {
    assert_eq!(effective_date(&monthly("2026-01-15"), "2026-11-14"), "2026-11-15");
    assert_eq!(effective_date(&monthly("2026-01-15"), "2026-11-15"), "2026-11-15");
    assert_eq!(effective_date(&monthly("2026-01-15"), "2026-11-16"), "2026-12-15");
    assert_eq!(effective_date(&monthly("2026-01-15"), "2026-12-16"), "2027-01-15");
    assert_eq!(effective_date(&monthly("2027-03-15"), "2026-12-16"), "2027-03-15");

    assert_eq!(effective_date(&monthly("2026-01-31"), "2026-02-01"), "2026-02-28");
    assert_eq!(effective_date(&monthly("2026-01-31"), "2026-03-01"), "2026-03-31");
    assert_eq!(effective_date(&monthly("2026-01-31"), "2026-04-01"), "2026-04-30");
    assert_eq!(effective_date(&monthly("2026-01-31"), "2026-05-01"), "2026-05-31");
    assert_eq!(effective_date(&monthly("2026-01-30"), "2027-02-01"), "2027-02-28");
    assert_eq!(effective_date(&monthly("2026-01-30"), "2028-02-01"), "2028-02-29");
    assert_eq!(effective_date(&monthly("2026-01-29"), "2027-02-01"), "2027-02-28");
    assert_eq!(effective_date(&monthly("2026-01-29"), "2028-02-28"), "2028-02-29");
    assert_eq!(effective_date(&monthly("2028-02-29"), "2028-03-01"), "2028-03-29");
    assert_eq!(read_item(&monthly("2026-01-31"), "2026-02-28"), Reading::Today);
    assert_eq!(effective_date(&monthly("2026-01-31"), "2100-02-01"), "2100-02-28");
}

#[test]
fn weekly_repeat_across_weeks_years_and_leap_days() {
    let mon_fri = weekly(vec![1, 5], "2026-01-01");
    assert_eq!(effective_date(&mon_fri, "2026-12-23"), "2026-12-25");
    assert_eq!(effective_date(&mon_fri, "2026-12-25"), "2026-12-25");
    assert_eq!(effective_date(&mon_fri, "2026-12-26"), "2026-12-28");
    assert_eq!(effective_date(&mon_fri, "2026-12-29"), "2027-01-01");
    assert_eq!(effective_date(&weekly(vec![0], "2026-01-01"), "2028-02-28"), "2028-03-05");
    assert_eq!(effective_date(&weekly(vec![1], "2027-02-03"), "2026-12-23"), "2027-02-08");

    let mut anniv = monthly("2026-01-31");
    anniv.kind = Kind::Anniversary;
    assert_eq!(read_item(&anniv, "2026-02-28"), Reading::Day(29));
    let mut future_anniv = weekly(vec![1], "2026-12-25");
    future_anniv.kind = Kind::Anniversary;
    assert_eq!(read_item(&future_anniv, "2026-12-23"), Reading::Left(2));
}

#[test]
fn lunar_yearly_repeat_and_years_since() {
    let mut bday = item("lunar-bday", "1995-09-09");
    bday.calendar = Calendar::Lunar;
    bday.lunar = Some(LunarDate { year: 1995, month: 8, day: 15, leap: false });
    bday.repeat = true;
    assert_eq!(effective_date(&bday, "2026-09-20"), "2026-09-25");
    assert_eq!(read_item(&bday, "2026-09-20"), Reading::Left(5));
    assert_eq!(effective_date(&bday, "2026-09-26"), "2027-09-15");
    assert_eq!(years_since(&bday, "2026-09-25"), 31);

    let mut leap_anniv = item("lunar-leap", "2025-07-29");
    leap_anniv.calendar = Calendar::Lunar;
    leap_anniv.lunar = Some(LunarDate { year: 2025, month: 6, day: 5, leap: true });
    leap_anniv.kind = Kind::Anniversary;
    leap_anniv.repeat = true;
    assert_eq!(effective_date(&leap_anniv, "2026-01-01"), "2026-07-18");
    assert!(matches!(read_item(&leap_anniv, "2026-07-18"), Reading::Day(_)));
    assert_eq!(years_since(&leap_anniv, "2026-07-18"), 1);
}

#[test]
fn time_zone_offsets_follow_local_calendar_day() {
    let utc_2026_12_31_20h = day::wall("2026-12-31", 20, 0, 0).expect("wall");
    let ny_today = day::today_from(utc_2026_12_31_20h, -300);
    let sh_today = day::today_from(utc_2026_12_31_20h, 480);
    assert_eq!(ny_today, "2026-12-31");
    assert_eq!(sh_today, "2027-01-01");
    let payday = monthly("2026-01-31");
    assert_eq!(read_item(&payday, &ny_today), Reading::Today);
    assert_eq!(read_item(&payday, &sh_today), Reading::Left(30));

    let week = weekly(vec![0, 3], "2026-01-01");
    for offset in [-300, 0, 120, 480, 630] {
        let start = day::wall("2026-02-01", 0, 0, offset).expect("start");
        let mut seen = Vec::new();
        for step in 0..400 {
            let today = day::today_from(start + step * day::DAY_MS + 12 * day::HOUR_MS, offset);
            seen.push((today.clone(), effective_date(&payday, &today), effective_date(&week, &today)));
        }
        assert!(seen.iter().any(|(d, m, w)| d == "2026-02-28" && m == "2026-02-28" && w == "2026-03-01"));
    }
}

#[test]
fn sorting_page_view_bar_item_and_past_hide() {
    let today = "2026-11-19";
    let mut birthday = item("birthday", "2026-12-01");
    birthday.pinned = true;
    let mut together = item("together", "2024-01-30");
    together.kind = Kind::Anniversary;
    let items = vec![
        item("exam", "2026-12-19"),
        item("past", "2026-11-10"),
        birthday,
        item("spring", "2027-02-02"),
        together,
    ];
    let defaults = Settings::default();
    let view = page_view(&items, &defaults, today);
    assert_eq!(view.hero.map(|i| i.id.as_str()), Some("birthday"));
    let row_ids: Vec<&str> = view.rows.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(row_ids, ["exam", "spring", "together", "past"]);
    assert_eq!(view.hidden, 0);

    let short = page_view(&items, &Settings { page_rows: 3, ..Settings::default() }, today);
    assert_eq!(short.rows.len(), 3);
    assert_eq!(short.hidden, 1);
    assert!(page_view(&items, &Settings { page_rows: 0, ..Settings::default() }, today).rows.is_empty());

    let hidden = page_view(&items, &Settings { past_mode: PastMode::Hide, ..Settings::default() }, today);
    assert!(!hidden.rows.iter().any(|i| i.id == "past"));

    let manual = page_view(&items, &Settings { order: SortOrder::Manual, ..Settings::default() }, today);
    let manual_ids: Vec<&str> = manual.rows.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(manual_ids, ["exam", "past", "spring", "together"]);

    assert_eq!(bar_item(&items, &defaults, today).map(|i| i.id.as_str()), Some("birthday"));
    let mut far_pin = item("far", "2027-06-01");
    far_pin.pinned = true;
    let pair = vec![item("near", "2026-11-25"), far_pin];
    assert_eq!(bar_item(&pair, &Settings { bar_target: BarTarget::Pinned, ..Settings::default() }, today).map(|i| i.id.as_str()), Some("far"));
    assert_eq!(bar_item(&pair, &Settings { bar_target: BarTarget::Nearest, ..Settings::default() }, today).map(|i| i.id.as_str()), Some("near"));
    assert_eq!(bar_item(&[item("x", "2026-11-01")], &Settings { past_mode: PastMode::Hide, ..Settings::default() }, today), None);
}

#[test]
fn book_crud_limits_invariants_and_sample_protection() {
    let mut book = Book::default();
    let long_title = "a".repeat(120);
    let first = book
        .add(DraftInput {
            title: long_title,
            date: "2026-12-23".into(),
            calendar: Calendar::Solar,
            lunar: None,
            kind: Kind::Countdown,
            repeat: false,
            repeat_rule: Some(RepeatRule::Week { weekdays: vec![5, 1, 1] }),
        })
        .expect("add");
    assert_eq!(book.items.len(), 1);
    assert_eq!(book.items[0].title.chars().count(), 80);
    assert!(book.items[0].pinned);
    assert_eq!(book.items[0].date, "2026-12-25");
    assert_eq!(book.items[0].repeat_rule, Some(RepeatRule::Week { weekdays: vec![1, 5] }));

    let bad_week = book.add(DraftInput {
        title: "Bad".into(),
        date: "2026-12-23".into(),
        calendar: Calendar::Solar,
        lunar: None,
        kind: Kind::Countdown,
        repeat: false,
        repeat_rule: Some(RepeatRule::Week { weekdays: vec![] }),
    });
    assert_eq!(bad_week, Err(DraftError::InvalidRepeat));

    let lunar_item = book
        .add(DraftInput {
            title: "Lunar".into(),
            date: "2026-09-25".into(),
            calendar: Calendar::Lunar,
            lunar: Some(LunarDate { year: 2026, month: 8, day: 15, leap: false }),
            kind: Kind::Countdown,
            repeat: true,
            repeat_rule: Some(RepeatRule::Month),
        })
        .expect("lunar");
    assert_eq!(book.items[1].repeat_rule, None);
    assert!(book.items[1].repeat);

    assert!(!book.restore_sample(true, "2026-12-23", ["a".into(), "b".into(), "c".into()]));
    assert_eq!(book.items.len(), 2);

    assert!(book.toggle_pin(&lunar_item));
    assert!(!book.items[0].pinned && book.items[1].pinned);
    assert!(book.move_before(&lunar_item, Some(&first)));
    assert_eq!(book.items[0].id, lunar_item);

    for i in 2..MAX_ITEMS {
        book.add(DraftInput {
            title: format!("E{i}"),
            date: "2027-01-01".into(),
            calendar: Calendar::Solar,
            lunar: None,
            kind: Kind::Countdown,
            repeat: false,
            repeat_rule: None,
        })
        .expect("fill");
    }
    let overflow = book.add(DraftInput {
        title: "Overflow".into(),
        date: "2027-01-01".into(),
        calendar: Calendar::Solar,
        lunar: None,
        kind: Kind::Countdown,
        repeat: false,
        repeat_rule: None,
    });
    assert_eq!(overflow, Err(DraftError::Full));

    let mut dup1 = item("dup", "2027-01-01");
    dup1.pinned = true;
    let mut dup2 = item("dup", "2027-02-01");
    dup2.pinned = true;
    let mut extra_pin = item("second", "2027-03-01");
    extra_pin.pinned = true;
    let mut broken = item("broken", "2027-02-30");
    broken.pinned = true;
    let mut raw = vec![dup1, dup2, extra_pin, broken];
    enforce_invariants(&mut raw);
    assert_eq!(raw.len(), 2);
    assert!(raw[0].pinned && !raw[1].pinned);

    let titles = || ["甲".to_owned(), "乙".to_owned(), "丙".to_owned()];
    assert_eq!(sample_items(true, "2027-01-15", titles()).len(), 3);
    assert_eq!(sample_items(false, "2027-01-15", titles())[1].title, "乙");
}

#[test]
fn due_reminders_priority_ahead_date_and_reminded_dedup() {
    let mut bday = item("bday", "1990-11-20");
    bday.repeat = true;
    let items = vec![item("today", "2026-11-19"), bday, monthly("2026-01-31"), weekly(vec![1, 5], "2026-01-01")];
    let settings = Settings { remind_on_day: true, remind_ahead: true, ahead_days: 1, ..Settings::default() };
    let empty = Reminded::default();

    let due = remind::due_entries(&items, &settings, &empty, "2026-11-19");
    assert_eq!(due.len(), 3);
    assert_eq!((due[0].id.as_str(), due[0].kind, due[0].date.as_str()), ("today", DueKind::Day, "2026-11-19"));
    assert_eq!((due[1].id.as_str(), due[1].kind, due[1].date.as_str(), due[1].years), ("bday", DueKind::Ahead, "2026-11-20", 36));
    assert_eq!((due[2].id.as_str(), due[2].kind, due[2].date.as_str()), ("week", DueKind::Ahead, "2026-11-20"));

    let mut done = Reminded::default();
    done.mark("2026-11-19", "today");
    let after_mark = remind::due_entries(&items, &settings, &done, "2026-11-19");
    assert_eq!(after_mark.len(), 2);
    assert_eq!(after_mark[0].id, "bday");
    assert_eq!(after_mark[1].id, "week");

    let mon_fri = vec![weekly(vec![1, 5], "2026-01-01")];
    let both = Settings { remind_on_day: true, remind_ahead: true, ahead_days: 3, ..Settings::default() };
    let collision = remind::due_entries(&mon_fri, &both, &empty, "2026-12-25");
    assert_eq!(collision.len(), 1);
    assert_eq!(collision[0].kind, DueKind::Day);

    let ahead_only = Settings { remind_on_day: false, remind_ahead: true, ahead_days: 3, ..Settings::default() };
    let ahead_week = remind::due_entries(&mon_fri, &ahead_only, &empty, "2026-12-25");
    assert_eq!(ahead_week.len(), 1);
    assert_eq!((ahead_week[0].kind, ahead_week[0].date.as_str()), (DueKind::Ahead, "2026-12-28"));

    let month_ahead = remind::due_entries(&[monthly("2026-01-31")], &ahead_only, &empty, "2027-02-25");
    assert_eq!(month_ahead.len(), 1);
    assert_eq!((month_ahead[0].kind, month_ahead[0].date.as_str()), (DueKind::Ahead, "2027-02-28"));

    let mut non_rep_anniv = item("anniv", "2025-11-19");
    non_rep_anniv.kind = Kind::Anniversary;
    assert!(remind::due_entries(&[non_rep_anniv], &settings, &empty, "2026-11-19").is_empty());
}
