use world_clock::civil::{DAY_MS, HOUR_MS, MINUTE_MS, SECOND_MS, days_from_civil};
use world_clock::clock::{
    Half, clock_uses_12_hour, format_diff_text, format_time, format_utc_offset, info_for_offset,
    ms_until_next_tick, parts_from_offset, uses_12_hour, zone_info,
};
use world_clock::model::{ClockFormat, DiffMode, TimeFormat};

fn utc_ms(year: i32, month: u32, day: u32, h: i64, m: i64, s: i64) -> i64 {
    days_from_civil(year, month, day) * DAY_MS + h * HOUR_MS + m * MINUTE_MS + s * SECOND_MS
}

#[test]
fn time_formatting_offsets_and_day_boundaries() {
    let at = utc_ms(2026, 11, 19, 23, 5, 9);
    let tokyo = zone_info(at, "Asia/Tokyo", 0).expect("tokyo");
    assert_eq!((tokyo.parts.hour, tokyo.parts.minute, tokyo.parts.second), (8, 5, 9));
    assert_eq!(tokyo.day_diff, 1);
    assert_eq!(tokyo.offset_quarters, 36);
    assert!(tokyo.is_daytime);
    assert_eq!(format_utc_offset(tokyo.utc_offset_minutes), "UTC+9");

    let kolkata = zone_info(at, "Asia/Kolkata", 0).expect("kolkata");
    assert_eq!(format_utc_offset(kolkata.utc_offset_minutes), "UTC+5:30");
    let nyc = zone_info(at, "America/New_York", 0).expect("nyc");
    assert_eq!(format_utc_offset(nyc.utc_offset_minutes), "UTC-5");
    assert!(!nyc.is_daytime);

    let t24 = format_time(tokyo.parts, false, false);
    assert_eq!((t24.time.as_str(), t24.half), ("08:05", None));
    assert_eq!(format_time(tokyo.parts, false, true).time, "08:05:09");
    let t12 = format_time(tokyo.parts, true, false);
    assert_eq!((t12.time.as_str(), t12.half), ("8:05", Some(Half::Am)));

    let utc = zone_info(at, "UTC", 0).expect("utc");
    assert_eq!(format_time(utc.parts, true, false).half, Some(Half::Pm));

    let midnight = parts_from_offset(utc_ms(2026, 11, 19, 0, 5, 0), 0);
    assert_eq!(format_time(midnight, true, false).time, "12:05");
    let noon = parts_from_offset(utc_ms(2026, 11, 19, 12, 0, 0), 0);
    assert_eq!(format_time(noon, true, false).half, Some(Half::Pm));

    assert!(!uses_12_hour(TimeFormat::System, true));
    assert!(uses_12_hour(TimeFormat::System, false));
    assert!(!uses_12_hour(TimeFormat::H24, false));
    assert!(uses_12_hour(TimeFormat::H12, true));
    assert!(!clock_uses_12_hour(ClockFormat::H24, false));
    assert!(clock_uses_12_hour(ClockFormat::H12, true));
}

#[test]
fn day_diff_distinguishes_two_day_gap_and_daytime_edges() {
    let at = utc_ms(2026, 6, 10, 10, 30, 0);
    let kiribati_from_samoa = info_for_offset(at, 840, -660);
    assert_eq!(kiribati_from_samoa.day_diff, 2);
    let samoa_from_kiribati = info_for_offset(at, -660, 840);
    assert_eq!(samoa_from_kiribati.day_diff, -2);

    assert!(!info_for_offset(utc_ms(2026, 6, 10, 5, 59, 0), 0, 0).is_daytime);
    assert!(info_for_offset(utc_ms(2026, 6, 10, 6, 0, 0), 0, 0).is_daytime);
    assert!(info_for_offset(utc_ms(2026, 6, 10, 17, 59, 0), 0, 0).is_daytime);
    assert!(!info_for_offset(utc_ms(2026, 6, 10, 18, 0, 0), 0, 0).is_daytime);
}

#[test]
fn diff_text_handles_long_short_zero_and_fractions() {
    let ahead = |h: &str| format!("+{h}h");
    let behind = |h: &str| format!("-{h}h");
    assert_eq!(format_diff_text(36, DiffMode::Long, "same", ahead, behind), "+9h");
    assert_eq!(format_diff_text(-22, DiffMode::Long, "same", ahead, behind), "-5.5h");
    assert_eq!(format_diff_text(23, DiffMode::Short, "same", ahead, behind), "+5.75");
    assert_eq!(format_diff_text(-12, DiffMode::Short, "same", ahead, behind), "-3");
    assert_eq!(format_diff_text(0, DiffMode::Short, "same", ahead, behind), "same");
    assert_eq!(format_diff_text(12, DiffMode::None, "same", ahead, behind), "");
}

#[test]
fn tick_alignment_jumps_past_50ms_floor() {
    assert_eq!(ms_until_next_tick(60_000 * 10 + 15_000, false), 45_000);
    assert_eq!(ms_until_next_tick(60_000 * 10 + 59_980, false), 60_020);
    assert_eq!(ms_until_next_tick(1_250, true), 750);
    assert_eq!(ms_until_next_tick(1_980, true), 1_020);
}
