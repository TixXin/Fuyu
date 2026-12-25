use std::collections::{BTreeMap, BTreeSet};

use daily_widgets::days::{
    DAY_MS, Greeting, HOUR_MS, civil_from_days, day_key_from_days, days_from_civil, iso_weekday,
    next_boundary_utc_ms, parse_day_key, streak_length, week_days, year_stats,
};
use daily_widgets::model::{
    clean_water_goal, next_water_goal, prune_recent, truncate_chars, without_habit,
};
use daily_widgets::sun::{
    CITIES, DEFAULT_LATITUDE, ZoneRule, city_for_zone, minutes_text, rule_offset_minutes, sun_day,
    sun_place, zoned_clock,
};

#[test]
fn civil_dates_round_trip_and_reject_broken_strings() {
    for (year, month, day) in [
        (1970, 1, 1),
        (2000, 2, 29),
        (2024, 2, 29),
        (2026, 12, 31),
        (2027, 1, 15),
        (2028, 3, 1),
    ] {
        let days = days_from_civil(year, month, day);
        assert_eq!(civil_from_days(days), (year, month, day));
        let key = day_key_from_days(days);
        assert_eq!(parse_day_key(&key), Some(days));
    }
    assert_eq!(days_from_civil(1970, 1, 1), 0);
    assert_eq!(iso_weekday(days_from_civil(2027, 1, 15)), 5);
    let week = week_days(days_from_civil(2027, 1, 15));
    assert_eq!(day_key_from_days(week[0]), "2027-01-11");
    assert_eq!(day_key_from_days(week[6]), "2027-01-17");

    for bad in [
        "",
        "2027/01/05",
        "2027-1-5",
        "2027-02-29",
        "2027-13-01",
        "2027-00-10",
        "2027-04-31",
        "2027-01-00",
        "abcd-ef-gh",
    ] {
        assert_eq!(parse_day_key(bad), None, "{bad}");
    }
}

#[test]
fn greetings_and_next_boundaries_follow_local_hours() {
    assert_eq!(Greeting::of_hour(0), Greeting::Night);
    assert_eq!(Greeting::of_hour(5), Greeting::Night);
    assert_eq!(Greeting::of_hour(6), Greeting::Morning);
    assert_eq!(Greeting::of_hour(10), Greeting::Morning);
    assert_eq!(Greeting::of_hour(11), Greeting::Noon);
    assert_eq!(Greeting::of_hour(13), Greeting::Noon);
    assert_eq!(Greeting::of_hour(14), Greeting::Afternoon);
    assert_eq!(Greeting::of_hour(17), Greeting::Afternoon);
    assert_eq!(Greeting::of_hour(18), Greeting::Evening);
    assert_eq!(Greeting::of_hour(22), Greeting::Evening);
    assert_eq!(Greeting::of_hour(23), Greeting::Night);

    let base_day = days_from_civil(2027, 1, 15) * DAY_MS;
    let utc_at_08_shanghai = (base_day + 8 * HOUR_MS - 8 * HOUR_MS) as u64;
    assert_eq!(
        next_boundary_utc_ms(utc_at_08_shanghai, 480),
        base_day + 11 * HOUR_MS - 8 * HOUR_MS
    );
    let utc_at_2330_ny = (base_day + 23 * HOUR_MS + 1_800_000 + 5 * HOUR_MS) as u64;
    assert_eq!(
        next_boundary_utc_ms(utc_at_2330_ny, -300),
        base_day + DAY_MS + 5 * HOUR_MS
    );
}

#[test]
fn streak_longer_than_seventy_days_survives_pruning() {
    let today = days_from_civil(2027, 1, 15);
    let checkins: BTreeSet<String> = (0..120)
        .map(|back| day_key_from_days(today - back))
        .collect();
    let mut water = BTreeMap::from([
        ("2026-09-01".to_owned(), 4_u32),
        ("2027-01-15".to_owned(), 2_u32),
    ]);
    prune_recent(&mut water, today);
    assert_eq!(water.keys().collect::<Vec<_>>(), ["2027-01-15"]);
    assert_eq!(streak_length(&checkins, today), 120);

    let mut without_today = checkins.clone();
    without_today.remove("2027-01-15");
    assert_eq!(streak_length(&without_today, today), 119);

    without_today.remove("2027-01-14");
    assert_eq!(streak_length(&without_today, today), 0);
}

#[test]
fn removing_a_habit_drops_its_entries_and_shifts_later_indices() {
    let mut habits = BTreeMap::from([
        ("2027-01-14".to_owned(), vec![0, 1, 3]),
        ("2027-01-15".to_owned(), vec![1]),
    ]);
    without_habit(&mut habits, 1);
    assert_eq!(
        habits,
        BTreeMap::from([("2027-01-14".to_owned(), vec![0, 2])])
    );
}

#[test]
fn water_goals_cycle_and_character_limits_count_unicode_scalars() {
    assert_eq!(clean_water_goal(99), 8);
    assert_eq!(next_water_goal(8), 10);
    assert_eq!(next_water_goal(10), 12);
    assert_eq!(next_water_goal(12), 6);
    assert_eq!(next_water_goal(6), 8);

    let (short, cut) = truncate_chars("每日阅读习惯打卡记录测试超长名字甲乙丙", 16);
    assert!(cut);
    assert_eq!(short.chars().count(), 16);
    let (same, not_cut) = truncate_chars("正好六个汉字", 16);
    assert!(!not_cut);
    assert_eq!(same, "正好六个汉字");
}

#[test]
fn year_progress_and_days_left_are_exact_across_leap_years_and_dst() {
    let jan_1_2027 = days_from_civil(2027, 1, 1) * DAY_MS;
    let stats_start = year_stats(jan_1_2027);
    assert_eq!((stats_start.year, stats_start.percent, stats_start.days_left), (2027, 0, 365));

    let dec_31_2027 = days_from_civil(2027, 12, 31) * DAY_MS + 23 * HOUR_MS;
    let stats_end = year_stats(dec_31_2027);
    assert_eq!((stats_end.year, stats_end.percent, stats_end.days_left), (2027, 99, 1));

    let jan_1_2028 = days_from_civil(2028, 1, 1) * DAY_MS;
    assert_eq!(year_stats(jan_1_2028).days_left, 366);

    let summer_day = days_from_civil(2027, 7, 1) * DAY_MS + 12 * HOUR_MS;
    assert_eq!(
        year_stats(summer_day).days_left,
        days_from_civil(2028, 1, 1) - days_from_civil(2027, 7, 1)
    );
}

#[test]
fn cities_time_zones_and_sunrise_sunset_cover_all_thirty_five_places() {
    let ids: BTreeSet<&str> = CITIES.iter().map(|city| city.id).collect();
    assert_eq!(ids.len(), 35);

    assert_eq!(city_for_zone("Asia/Shanghai").map(|c| c.id), Some("shanghai"));
    assert_eq!(city_for_zone("America/Los_Angeles").map(|c| c.id), Some("losAngeles"));
    assert_eq!(city_for_zone("PRC").map(|c| c.id), Some("shanghai"));
    assert_eq!(city_for_zone("Japan").map(|c| c.id), Some("tokyo"));
    assert_eq!(city_for_zone("Etc/Unknown"), None);

    let fallback = sun_place(None, Some("Etc/Unknown"));
    assert_eq!((fallback.city, fallback.latitude, fallback.longitude), (None, DEFAULT_LATITUDE, None));

    let june_utc = days_from_civil(2026, 6, 1) * DAY_MS;
    let jan_utc = days_from_civil(2026, 1, 15) * DAY_MS;

    assert_eq!(
        zoned_clock(june_utc, city_for_zone("Asia/Tokyo"), 0).offset,
        540
    );
    assert_eq!(
        rule_offset_minutes(ZoneRule::Eu { std_min: 0, dst_min: 60 }, jan_utc),
        0
    );
    assert_eq!(
        rule_offset_minutes(ZoneRule::Eu { std_min: 0, dst_min: 60 }, june_utc),
        60
    );
    assert_eq!(
        rule_offset_minutes(ZoneRule::NorthAmerica { std_min: -300, dst_min: -240 }, jan_utc),
        -300
    );
    assert_eq!(
        rule_offset_minutes(ZoneRule::NorthAmerica { std_min: -300, dst_min: -240 }, june_utc),
        -240
    );
    assert_eq!(rule_offset_minutes(ZoneRule::AustraliaSe, jan_utc), 660);
    assert_eq!(rule_offset_minutes(ZoneRule::AustraliaSe, june_utc), 600);
    assert_eq!(rule_offset_minutes(ZoneRule::NewZealand, jan_utc), 780);
    assert_eq!(rule_offset_minutes(ZoneRule::NewZealand, june_utc), 720);

    for city in &CITIES {
        let clock = zoned_clock(june_utc, Some(city), 480);
        let sun = sun_day(clock, city.lat, Some(city.lon));
        assert!(sun.rise < sun.set, "{}", city.id);
        assert_eq!(minutes_text(sun.rise).len(), 5);
        assert_eq!(minutes_text(sun.set).len(), 5);
    }
}
