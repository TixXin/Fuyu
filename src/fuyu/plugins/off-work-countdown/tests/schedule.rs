use std::collections::BTreeMap;

use off_work_countdown::model::{HolidayDay, OffWorkSettings, PaydayAdjust, RestMode, ShiftProblem, clean_payday_day, clean_salary, parse_clock_minutes, parse_date_key};
use off_work_countdown::schedule::{
    BUBBLE_MS, DAY_MS, OffWorkPhase, bubble_window, civil_from_days, compute_next_payday, count_workdays_in_month, days_from_civil, evaluate_off_work, format_bar_clock, format_date_key, format_hero_clock, format_money, holiday_query_range, is_big_week_date, is_workday_date, next_clock_out_utc_ms,
};

const OFFSET_CN: i32 = 480;

fn utc_for_local(year: i32, month: u8, day: u8, hour: u32, minute: u32, second: u32, offset_min: i32) -> i64 {
    let day_num = days_from_civil(year, month, day);
    let local_ms = day_num * DAY_MS + i64::from(hour) * 3_600_000 + i64::from(minute) * 60_000 + i64::from(second) * 1_000;
    local_ms - i64::from(offset_min) * 60_000
}

fn holiday_map(items: &[(&str, &str, bool)]) -> BTreeMap<String, HolidayDay> {
    items
        .iter()
        .map(|(date, name, off)| ((*date).to_owned(), HolidayDay { date: (*date).to_owned(), name: (*name).to_owned(), off: *off }))
        .collect()
}

#[test]
fn civil_date_roundtrip_and_leap_years() {
    for (y, m, d) in [(1970, 1, 1), (2000, 2, 29), (2024, 2, 29), (2025, 12, 31), (2026, 1, 1), (2026, 11, 19)] {
        let num = days_from_civil(y, m, d);
        assert_eq!(civil_from_days(num), (y, m, d));
    }
    assert!(parse_date_key("2024-02-29").is_some());
    assert!(parse_date_key("2025-02-29").is_none());
    assert!(parse_clock_minutes("00:00") == Some(0));
    assert!(parse_clock_minutes("23:59") == Some(1439));
    assert!(parse_clock_minutes("24:00").is_none());
    assert!(parse_clock_minutes("9:00").is_none());
}

#[test]
fn rest_modes_handle_double_single_and_alternate_weeks_with_anchor() {
    let empty = BTreeMap::new();
    let double = OffWorkSettings { rest_mode: RestMode::Double, big_week_anchor: "2026-01-05".into(), use_holidays: false, ..OffWorkSettings::default() };
    assert!(is_workday_date(2026, 1, 9, &double, &empty));
    assert!(!is_workday_date(2026, 1, 10, &double, &empty));
    assert!(!is_workday_date(2026, 1, 11, &double, &empty));

    let single = OffWorkSettings { rest_mode: RestMode::Single, ..double.clone() };
    assert!(is_workday_date(2026, 1, 10, &single, &empty));
    assert!(!is_workday_date(2026, 1, 11, &single, &empty));

    let alt = OffWorkSettings { rest_mode: RestMode::Alternate, ..double };
    assert!(is_big_week_date(2026, 1, 10, "2026-01-05"));
    assert!(!is_workday_date(2026, 1, 10, &alt, &empty));
    assert!(!is_big_week_date(2026, 1, 17, "2026-01-05"));
    assert!(is_workday_date(2026, 1, 17, &alt, &empty));
    assert!(!is_workday_date(2026, 1, 18, &alt, &empty));
    assert!(!is_big_week_date(2026, 1, 3, "2026-01-05"));
    assert!(is_workday_date(2026, 1, 3, &alt, &empty));
    assert!(is_big_week_date(2025, 12, 27, "2026-01-05"));
    assert!(!is_workday_date(2025, 12, 27, &alt, &empty));
}

#[test]
fn statutory_holidays_and_makeup_workdays_override_rest_mode_only_when_enabled() {
    let holidays = holiday_map(&[
        ("2026-10-01", "国庆节", true),
        ("2026-10-02", "国庆节", true),
        ("2026-10-10", "国庆节", false),
    ]);
    let on = OffWorkSettings { rest_mode: RestMode::Double, use_holidays: true, ..OffWorkSettings::default() };
    assert!(!is_workday_date(2026, 10, 1, &on, &holidays));
    assert!(is_workday_date(2026, 10, 10, &on, &holidays));

    let off = OffWorkSettings { use_holidays: false, ..on };
    assert!(is_workday_date(2026, 10, 1, &off, &holidays));
    assert!(!is_workday_date(2026, 10, 10, &off, &holidays));
}

#[test]
fn four_state_evaluation_covers_lunch_off_work_after_work_rest_day_and_progress() {
    let empty = BTreeMap::new();
    let settings = OffWorkSettings::default();

    let morning = evaluate_off_work(utc_for_local(2026, 11, 19, 10, 30, 0, OFFSET_CN), OFFSET_CN, &settings, &empty).unwrap();
    assert_eq!(morning.phase, OffWorkPhase::ToLunch);
    assert_eq!(morning.remaining_ms, 90 * 60_000);
    assert_eq!(morning.off_work_remaining_ms, Some(450 * 60_000));
    assert!(!morning.in_lunch);
    assert!((morning.work_progress - 1.5 / 7.5).abs() < 1e-6);

    let no_lunch_cd = OffWorkSettings { show_lunch_countdown: false, ..settings.clone() };
    let morning_off = evaluate_off_work(utc_for_local(2026, 11, 19, 10, 30, 0, OFFSET_CN), OFFSET_CN, &no_lunch_cd, &empty).unwrap();
    assert_eq!(morning_off.phase, OffWorkPhase::ToOffWork);
    assert_eq!(morning_off.remaining_ms, 450 * 60_000);

    let during_lunch = evaluate_off_work(utc_for_local(2026, 11, 19, 12, 45, 0, OFFSET_CN), OFFSET_CN, &settings, &empty).unwrap();
    assert_eq!(during_lunch.phase, OffWorkPhase::ToOffWork);
    assert!(during_lunch.in_lunch);
    assert!((during_lunch.work_progress - 3.0 / 7.5).abs() < 1e-6);

    let afternoon = evaluate_off_work(utc_for_local(2026, 11, 19, 15, 0, 0, OFFSET_CN), OFFSET_CN, &settings, &empty).unwrap();
    assert_eq!(afternoon.phase, OffWorkPhase::ToOffWork);
    assert!(!afternoon.in_lunch);
    assert_eq!(afternoon.remaining_ms, 180 * 60_000);
    assert!((afternoon.work_progress - 4.5 / 7.5).abs() < 1e-6);

    let before_work = evaluate_off_work(utc_for_local(2026, 11, 19, 8, 15, 0, OFFSET_CN), OFFSET_CN, &settings, &empty).unwrap();
    assert_eq!(before_work.phase, OffWorkPhase::AfterWork);
    assert!(before_work.before_work);
    assert_eq!(before_work.remaining_ms, 45 * 60_000);
    assert_eq!(before_work.work_progress, 0.0);

    let friday_evening = evaluate_off_work(utc_for_local(2026, 11, 20, 19, 0, 0, OFFSET_CN), OFFSET_CN, &settings, &empty).unwrap();
    assert_eq!(friday_evening.phase, OffWorkPhase::AfterWork);
    assert!(!friday_evening.before_work);
    assert_eq!(friday_evening.target_utc_ms, Some(utc_for_local(2026, 11, 23, 9, 0, 0, OFFSET_CN)));
    assert_eq!(friday_evening.rest_days_remaining, 2);

    let holidays = holiday_map(&[("2026-10-01", "国庆节", true), ("2026-10-02", "国庆节", true)]);
    let holiday = evaluate_off_work(utc_for_local(2026, 10, 1, 10, 0, 0, OFFSET_CN), OFFSET_CN, &settings, &holidays).unwrap();
    assert_eq!(holiday.phase, OffWorkPhase::RestDay);
    assert_eq!(holiday.holiday_name.as_deref(), Some("国庆节"));
    assert_eq!(holiday.rest_days_remaining, 4);
    assert_eq!(holiday.target_utc_ms, Some(utc_for_local(2026, 10, 5, 9, 0, 0, OFFSET_CN)));
}

#[test]
fn lunch_break_can_move_one_field_at_a_time_to_a_later_shift() {
    let empty = BTreeMap::new();
    let late = OffWorkSettings {
        work_start: "13:00".into(),
        work_end: "22:00".into(),
        lunch_start: "17:00".into(),
        lunch_end: "13:30".into(),
        ..OffWorkSettings::default()
    };
    let at = utc_for_local(2026, 11, 19, 14, 0, 0, OFFSET_CN);
    assert_eq!(evaluate_off_work(at, OFFSET_CN, &late, &empty).unwrap().phase, OffWorkPhase::ToOffWork);

    let moved = OffWorkSettings { lunch_end: "18:00".into(), ..late };
    let eval = evaluate_off_work(at, OFFSET_CN, &moved, &empty).unwrap();
    assert_eq!(eval.phase, OffWorkPhase::ToLunch);
    assert_eq!(eval.remaining_ms, 180 * 60_000);
}

#[test]
fn overnight_shift_spans_midnight_with_break_earnings_and_saturday_clock_out_bubble() {
    let empty = BTreeMap::new();
    let night = OffWorkSettings {
        work_start: "22:00".into(),
        work_end: "06:00".into(),
        lunch_enabled: true,
        lunch_start: "01:00".into(),
        lunch_end: "02:00".into(),
        show_lunch_countdown: true,
        show_earnings: true,
        monthly_salary: 21_000.0,
        off_work_bubble: true,
        use_holidays: false,
        ..OffWorkSettings::default()
    };

    let fri_23 = utc_for_local(2026, 11, 20, 23, 0, 0, OFFSET_CN);
    let eval_23 = evaluate_off_work(fri_23, OFFSET_CN, &night, &empty).unwrap();
    assert!(eval_23.overnight);
    assert!(!eval_23.in_overnight_carry);
    assert_eq!(eval_23.phase, OffWorkPhase::ToLunch);
    assert_eq!(eval_23.remaining_ms, 120 * 60_000);
    assert_eq!(eval_23.off_work_remaining_ms, Some(420 * 60_000));
    assert!((eval_23.work_progress - 1.0 / 7.0).abs() < 1e-6);

    let sat_0130 = utc_for_local(2026, 11, 21, 1, 30, 0, OFFSET_CN);
    let eval_break = evaluate_off_work(sat_0130, OFFSET_CN, &night, &empty).unwrap();
    assert!(eval_break.in_overnight_carry);
    assert!(eval_break.in_lunch);
    assert_eq!(eval_break.phase, OffWorkPhase::ToOffWork);
    assert!((eval_break.work_progress - 3.0 / 7.0).abs() < 1e-6);
    assert_eq!(eval_break.shift_key, "2026-11-20");

    let sat_0400 = utc_for_local(2026, 11, 21, 4, 0, 0, OFFSET_CN);
    let eval_late = evaluate_off_work(sat_0400, OFFSET_CN, &night, &empty).unwrap();
    assert!(eval_late.in_overnight_carry);
    assert!(!eval_late.in_lunch);
    assert!((eval_late.work_progress - 5.0 / 7.0).abs() < 1e-6);
    assert_eq!(next_clock_out_utc_ms(sat_0400, OFFSET_CN, &night, &empty), Some(utc_for_local(2026, 11, 21, 6, 0, 0, OFFSET_CN)));

    let sat_0601 = utc_for_local(2026, 11, 21, 6, 1, 0, OFFSET_CN);
    let eval_done = evaluate_off_work(sat_0601, OFFSET_CN, &night, &empty).unwrap();
    assert_eq!(eval_done.phase, OffWorkPhase::RestDay);
    assert_eq!(eval_done.target_utc_ms, Some(utc_for_local(2026, 11, 23, 22, 0, 0, OFFSET_CN)));
    let bubble = bubble_window(&eval_done, &night, sat_0601);
    assert_eq!(bubble, Some(("2026-11-20".to_owned(), 120_000)));

    let mon_0601 = utc_for_local(2026, 11, 23, 6, 1, 0, OFFSET_CN);
    let eval_mon = evaluate_off_work(mon_0601, OFFSET_CN, &night, &empty).unwrap();
    assert_eq!(eval_mon.phase, OffWorkPhase::AfterWork);
    assert!(eval_mon.before_work);
    assert_eq!(bubble_window(&eval_mon, &night, mon_0601), None);
}

#[test]
fn equal_or_invalid_shift_times_return_problem_without_panicking() {
    let empty = BTreeMap::new();
    let now = utc_for_local(2026, 11, 19, 10, 0, 0, OFFSET_CN);
    let same = OffWorkSettings { work_start: "09:00".into(), work_end: "09:00".into(), ..OffWorkSettings::default() };
    assert_eq!(evaluate_off_work(now, OFFSET_CN, &same, &empty), Err(ShiftProblem::SameStartEnd));

    let bad = OffWorkSettings { work_start: "25:99".into(), work_end: "18:00".into(), ..OffWorkSettings::default() };
    assert_eq!(evaluate_off_work(now, OFFSET_CN, &bad, &empty), Err(ShiftProblem::InvalidClock));
}

#[test]
fn clock_out_bubble_window_matches_three_minute_rule() {
    let empty = BTreeMap::new();
    let settings = OffWorkSettings { work_end: "18:00".into(), use_holidays: false, off_work_bubble: true, ..OffWorkSettings::default() };
    let clock_out = utc_for_local(2026, 11, 19, 18, 0, 0, OFFSET_CN);

    let before = evaluate_off_work(clock_out - 1_000, OFFSET_CN, &settings, &empty).unwrap();
    assert_eq!(bubble_window(&before, &settings, clock_out - 1_000), None);

    let at = evaluate_off_work(clock_out, OFFSET_CN, &settings, &empty).unwrap();
    assert_eq!(bubble_window(&at, &settings, clock_out), Some(("2026-11-19".into(), BUBBLE_MS as u64)));

    let almost_end = evaluate_off_work(clock_out + BUBBLE_MS - 1_000, OFFSET_CN, &settings, &empty).unwrap();
    assert_eq!(bubble_window(&almost_end, &settings, clock_out + BUBBLE_MS - 1_000), Some(("2026-11-19".into(), 1_000)));

    let expired = evaluate_off_work(clock_out + BUBBLE_MS, OFFSET_CN, &settings, &empty).unwrap();
    assert_eq!(bubble_window(&expired, &settings, clock_out + BUBBLE_MS), None);

    let off = OffWorkSettings { off_work_bubble: false, ..settings.clone() };
    assert_eq!(bubble_window(&at, &off, clock_out), None);

    let sat = utc_for_local(2026, 11, 21, 18, 0, 30, OFFSET_CN);
    let sat_eval = evaluate_off_work(sat, OFFSET_CN, &settings, &empty).unwrap();
    assert_eq!(bubble_window(&sat_eval, &settings, sat), None);
}

#[test]
fn payday_handles_adjustments_month_clamp_year_rollover_and_cross_month_bugs() {
    let empty = BTreeMap::new();
    let base = OffWorkSettings { payday_enabled: true, rest_mode: RestMode::Double, use_holidays: false, ..OffWorkSettings::default() };

    let before = compute_next_payday(utc_for_local(2026, 11, 10, 9, 0, 0, OFFSET_CN), OFFSET_CN, &OffWorkSettings { payday_day: 15, payday_adjust: PaydayAdjust::Before, ..base.clone() }, &empty).unwrap();
    assert_eq!((before.date.as_str(), before.days_left, before.is_today, before.adjusted), ("2026-11-13", 3, false, true));

    let after = compute_next_payday(utc_for_local(2026, 11, 10, 9, 0, 0, OFFSET_CN), OFFSET_CN, &OffWorkSettings { payday_day: 15, payday_adjust: PaydayAdjust::After, ..base.clone() }, &empty).unwrap();
    assert_eq!((after.date.as_str(), after.days_left, after.is_today, after.adjusted), ("2026-11-16", 6, false, true));

    let none = compute_next_payday(utc_for_local(2026, 11, 10, 9, 0, 0, OFFSET_CN), OFFSET_CN, &OffWorkSettings { payday_day: 15, payday_adjust: PaydayAdjust::None, ..base.clone() }, &empty).unwrap();
    assert_eq!((none.date.as_str(), none.days_left, none.is_today, none.adjusted), ("2026-11-15", 5, false, false));

    let today = compute_next_payday(utc_for_local(2026, 11, 13, 14, 0, 0, OFFSET_CN), OFFSET_CN, &OffWorkSettings { payday_day: 15, payday_adjust: PaydayAdjust::Before, ..base.clone() }, &empty).unwrap();
    assert_eq!((today.date.as_str(), today.days_left, today.is_today, today.adjusted), ("2026-11-13", 0, true, true));

    let feb = compute_next_payday(utc_for_local(2026, 2, 20, 9, 0, 0, OFFSET_CN), OFFSET_CN, &OffWorkSettings { payday_day: 31, payday_adjust: PaydayAdjust::Before, ..base.clone() }, &empty).unwrap();
    assert_eq!((feb.date.as_str(), feb.days_left, feb.is_today, feb.adjusted), ("2026-02-27", 7, false, true));

    let dec = compute_next_payday(utc_for_local(2026, 12, 20, 9, 0, 0, OFFSET_CN), OFFSET_CN, &OffWorkSettings { payday_day: 15, payday_adjust: PaydayAdjust::None, ..base.clone() }, &empty).unwrap();
    assert_eq!((dec.date.as_str(), dec.days_left, dec.is_today, dec.adjusted), ("2027-01-15", 26, false, false));

    let bug_before = compute_next_payday(
        utc_for_local(2026, 10, 31, 9, 0, 0, OFFSET_CN),
        OFFSET_CN,
        &OffWorkSettings { payday_day: 1, payday_adjust: PaydayAdjust::Before, ..base.clone() },
        &empty,
    ).unwrap();
    assert_eq!((bug_before.date.as_str(), bug_before.days_left, bug_before.is_today, bug_before.adjusted), ("2026-12-01", 31, false, false));

    let bug_after = compute_next_payday(
        utc_for_local(2026, 2, 1, 9, 0, 0, OFFSET_CN),
        OFFSET_CN,
        &OffWorkSettings { payday_day: 31, payday_adjust: PaydayAdjust::After, ..base },
        &empty,
    ).unwrap();
    assert_eq!((bug_after.date.as_str(), bug_after.days_left, bug_after.is_today, bug_after.adjusted), ("2026-02-02", 1, false, true));
}

#[test]
fn earnings_formatting_and_holiday_query_range_behave_as_specified() {
    let empty = BTreeMap::new();
    let settings = OffWorkSettings { show_earnings: true, monthly_salary: 21_000.0, use_holidays: false, ..OffWorkSettings::default() };
    assert_eq!(count_workdays_in_month(2026, 11, &settings, &empty), 21);

    let mid = evaluate_off_work(utc_for_local(2026, 11, 19, 14, 15, 0, OFFSET_CN), OFFSET_CN, &settings, &empty).unwrap();
    let earn = mid.earnings.unwrap();
    assert_eq!(earn.workdays_in_month, 21);
    assert!((earn.daily_rate - 1000.0).abs() < 1e-6);
    assert!((earn.earned - 500.0).abs() < 1e-6);

    let weekend = evaluate_off_work(utc_for_local(2026, 11, 21, 12, 0, 0, OFFSET_CN), OFFSET_CN, &settings, &empty).unwrap();
    assert_eq!(weekend.earnings.unwrap().earned, 0.0);

    let after = evaluate_off_work(utc_for_local(2026, 11, 19, 19, 0, 0, OFFSET_CN), OFFSET_CN, &settings, &empty).unwrap();
    assert!((after.earnings.unwrap().earned - 1000.0).abs() < 1e-6);

    assert_eq!(format_hero_clock(2 * 3_600_000 + 5 * 60_000 + 9_000, true, true), "02:05:09");
    assert_eq!(format_hero_clock(59_000, false, true), "00:00");
    assert_eq!(format_hero_clock(2 * 86_400_000 + 14 * 3_600_000 + 30 * 60_000, false, true), "2天 14:30");
    assert_eq!(format_hero_clock(2 * 86_400_000 + 14 * 3_600_000 + 30 * 60_000, false, false), "2d 14:30");
    assert_eq!(format_bar_clock(2 * 86_400_000 + 3 * 3_600_000, false, false), "2d 3h");
    assert_eq!(format_bar_clock(2 * 86_400_000 + 3 * 3_600_000, false, true), "2天3时");
    assert_eq!(format_bar_clock(2 * 86_400_000, false, true), "2天");
    assert_eq!(format_money(1234.5, "¥"), "¥1234.50");

    assert_eq!(clean_payday_day(0.0, 15), 1);
    assert_eq!(clean_payday_day(40.0, 15), 31);
    assert_eq!(clean_salary(1234.567, 10_000.0), 1234.57);
    assert_eq!(clean_salary(-5.0, 10_000.0), 10_000.0);

    let (from_may, to_may) = holiday_query_range(utc_for_local(2026, 5, 10, 9, 0, 0, OFFSET_CN), OFFSET_CN);
    assert_eq!(from_may, "2026-04-01");
    assert_eq!(to_may, "2027-02-28");

    let (from_nov, to_nov) = holiday_query_range(utc_for_local(2026, 11, 10, 9, 0, 0, OFFSET_CN), OFFSET_CN);
    assert_eq!(from_nov, "2026-10-01");
    assert_eq!(to_nov, "2027-12-31");
}

#[test]
fn sixty_consecutive_rest_days_returns_none_target_cleanly() {
    let start = days_from_civil(2026, 1, 1);
    let mut all_off = BTreeMap::new();
    for offset in 0..70 {
        let (y, m, d) = civil_from_days(start + offset);
        let key = format_date_key(y, m, d);
        all_off.insert(key.clone(), HolidayDay { date: key, name: "长假".into(), off: true });
    }
    let settings = OffWorkSettings { use_holidays: true, ..OffWorkSettings::default() };
    let eval = evaluate_off_work(utc_for_local(2026, 1, 1, 10, 0, 0, OFFSET_CN), OFFSET_CN, &settings, &all_off).unwrap();
    assert_eq!(eval.phase, OffWorkPhase::RestDay);
    assert_eq!(eval.target_utc_ms, None);
}
