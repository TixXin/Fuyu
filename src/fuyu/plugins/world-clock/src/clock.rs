use fuyu_plugin::Env;

use crate::civil::{DAY_MS, HOUR_MS, MINUTE_MS, SECOND_MS, civil_from_days, weekday_sun0};
use crate::model::{ClockDateMode, ClockFormat, ClockPrefs, DateMode, DiffMode, TimeFormat};
use crate::zone::offset_minutes_at_utc;

const WEEKDAYS_ZH: [&str; 7] = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];
const WEEKDAYS_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoneParts {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub weekday_sun0: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoneInfo {
    pub parts: ZoneParts,
    pub offset_quarters: i32,
    pub utc_offset_minutes: i32,
    pub day_diff: i32,
    pub is_daytime: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeTextParts {
    pub time: String,
    pub period: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClockChipFormatted {
    pub date: String,
    pub time: String,
    pub full: String,
    pub period: String,
    pub digits: String,
    pub period_first: bool,
}

pub fn is_zh(locale: &str) -> bool {
    locale.to_ascii_lowercase().starts_with("zh")
}

pub fn parts_from_offset(utc_ms: i64, offset_minutes: i32) -> ZoneParts {
    let local_ms = utc_ms + i64::from(offset_minutes) * MINUTE_MS;
    let days = local_ms.div_euclid(DAY_MS);
    let ms_of_day = local_ms.rem_euclid(DAY_MS);
    let (year, month, day) = civil_from_days(days);
    let hour = (ms_of_day / HOUR_MS) as u32;
    let minute = ((ms_of_day % HOUR_MS) / MINUTE_MS) as u32;
    let second = ((ms_of_day % MINUTE_MS) / SECOND_MS) as u32;
    ZoneParts {
        year,
        month,
        day,
        hour,
        minute,
        second,
        weekday_sun0: weekday_sun0(days),
    }
}

fn round_to_step(value: i32, step: i32) -> i32 {
    if value >= 0 {
        ((value + step / 2) / step) * step
    } else {
        ((value - step / 2) / step) * step
    }
}

pub fn info_for_offset(utc_ms: i64, offset_minutes: i32, local_offset_minutes: i32) -> ZoneInfo {
    let parts = parts_from_offset(utc_ms, offset_minutes);
    let z_days = (utc_ms + i64::from(offset_minutes) * MINUTE_MS).div_euclid(DAY_MS);
    let l_days = (utc_ms + i64::from(local_offset_minutes) * MINUTE_MS).div_euclid(DAY_MS);
    let diff_minutes = round_to_step(offset_minutes - local_offset_minutes, 15);
    let utc_offset = round_to_step(offset_minutes, 15);
    ZoneInfo {
        parts,
        offset_quarters: diff_minutes / 15,
        utc_offset_minutes: utc_offset,
        day_diff: (z_days - l_days) as i32,
        is_daytime: (6..18).contains(&parts.hour),
    }
}

pub fn zone_info(utc_ms: i64, time_zone: &str, local_offset_minutes: i32) -> Option<ZoneInfo> {
    let offset = offset_minutes_at_utc(time_zone, utc_ms)?;
    Some(info_for_offset(utc_ms, offset, local_offset_minutes))
}

pub fn local_info(utc_ms: i64, local_offset_minutes: i32) -> ZoneInfo {
    info_for_offset(utc_ms, local_offset_minutes, local_offset_minutes)
}

pub fn uses_12_hour(format: TimeFormat, zh: bool) -> bool {
    match format {
        TimeFormat::H12 => true,
        TimeFormat::H24 => false,
        TimeFormat::System => !zh,
    }
}

pub fn clock_uses_12_hour(format: ClockFormat, zh: bool) -> bool {
    match format {
        ClockFormat::H12 => true,
        ClockFormat::H24 => false,
        ClockFormat::System => !zh,
    }
}

pub fn format_time(parts: ZoneParts, twelve: bool, seconds: bool, zh: bool) -> TimeTextParts {
    let tail = if seconds {
        format!(":{:02}:{:02}", parts.minute, parts.second)
    } else {
        format!(":{:02}", parts.minute)
    };
    if !twelve {
        return TimeTextParts {
            time: format!("{:02}{tail}", parts.hour),
            period: String::new(),
        };
    }
    let am = parts.hour < 12;
    let period = if zh {
        if am { "上午" } else { "下午" }
    } else if am {
        "AM"
    } else {
        "PM"
    };
    let h12 = match parts.hour % 12 {
        0 => 12,
        h => h,
    };
    TimeTextParts {
        time: format!("{h12}{tail}"),
        period: period.to_owned(),
    }
}

pub fn join_time(parts: &TimeTextParts, zh: bool) -> String {
    if parts.period.is_empty() {
        return parts.time.clone();
    }
    if zh {
        format!("{} {}", parts.period, parts.time)
    } else {
        format!("{} {}", parts.time, parts.period)
    }
}

pub fn format_utc_offset(minutes: i32) -> String {
    let sign = if minutes < 0 { '-' } else { '+' };
    let abs = minutes.unsigned_abs();
    let h = abs / 60;
    let m = abs % 60;
    if m == 0 {
        format!("UTC{sign}{h}")
    } else {
        format!("UTC{sign}{h}:{m:02}")
    }
}

pub fn format_hours_quarters(abs_quarters: u32) -> String {
    let whole = abs_quarters / 4;
    match abs_quarters % 4 {
        0 => format!("{whole}"),
        1 => format!("{whole}.25"),
        2 => format!("{whole}.5"),
        _ => format!("{whole}.75"),
    }
}

pub fn format_diff_text(
    offset_quarters: i32,
    mode: DiffMode,
    same: &str,
    ahead: impl FnOnce(&str) -> String,
    behind: impl FnOnce(&str) -> String,
) -> String {
    if mode == DiffMode::None {
        return String::new();
    }
    if offset_quarters == 0 {
        return same.to_owned();
    }
    let hours = format_hours_quarters(offset_quarters.unsigned_abs());
    if mode == DiffMode::Short {
        let sign = if offset_quarters > 0 { '+' } else { '-' };
        return format!("{sign}{hours}");
    }
    if offset_quarters > 0 {
        ahead(&hours)
    } else {
        behind(&hours)
    }
}

pub fn format_diff(offset_quarters: i32, mode: DiffMode, env: &Env) -> String {
    format_diff_text(
        offset_quarters,
        mode,
        env.t("time.same"),
        |hours| env.tf("time.ahead", &[("hours", &hours)]),
        |hours| env.tf("time.behind", &[("hours", &hours)]),
    )
}

pub fn format_date_text(info: &ZoneInfo, mode: DateMode, zh: bool, env: &Env) -> String {
    match mode {
        DateMode::None => String::new(),
        DateMode::Relative => match info.day_diff {
            0 => String::new(),
            1 => env.t("time.tomorrow").to_owned(),
            -1 => env.t("time.yesterday").to_owned(),
            days if days > 1 => env.tf("time.daysAhead", &[("days", &days)]),
            days => env.tf("time.daysBehind", &[("days", &days.unsigned_abs())]),
        },
        DateMode::Always => {
            let wd_idx = usize::try_from(info.parts.weekday_sun0).unwrap_or(0).min(6);
            if zh {
                format!(
                    "{}月{}日 {}",
                    info.parts.month, info.parts.day, WEEKDAYS_ZH[wd_idx]
                )
            } else {
                let m_idx = usize::try_from(info.parts.month.saturating_sub(1))
                    .unwrap_or(0)
                    .min(11);
                format!(
                    "{}, {} {}",
                    WEEKDAYS_EN[wd_idx], MONTHS_EN[m_idx], info.parts.day
                )
            }
        }
    }
}

pub fn format_clock_chip(parts: ZoneParts, prefs: &ClockPrefs, zh: bool) -> ClockChipFormatted {
    let twelve = clock_uses_12_hour(prefs.format, zh);
    let tail = if prefs.show_seconds {
        format!(":{:02}:{:02}", parts.minute, parts.second)
    } else {
        format!(":{:02}", parts.minute)
    };
    let (period, digits, period_first, time) = if !twelve {
        let digits = format!("{:02}{tail}", parts.hour);
        (String::new(), digits.clone(), false, digits)
    } else {
        let am = parts.hour < 12;
        let h12 = match parts.hour % 12 {
            0 => 12,
            h => h,
        };
        let digits = format!("{h12:02}{tail}");
        if zh {
            let period = if am { "上午" } else { "下午" }.to_owned();
            let time = format!("{period}{digits}");
            (period, digits, true, time)
        } else {
            let period = if am { "AM" } else { "PM" }.to_owned();
            let time = format!("{digits} {period}");
            (period, digits, false, time)
        }
    };
    let wd_idx = usize::try_from(parts.weekday_sun0).unwrap_or(0).min(6);
    let weekday = if zh {
        WEEKDAYS_ZH[wd_idx]
    } else {
        WEEKDAYS_EN[wd_idx]
    };
    let date = match prefs.date_mode {
        ClockDateMode::None => String::new(),
        ClockDateMode::Short => format!("{:02}/{:02}", parts.month, parts.day),
        ClockDateMode::Weekday => weekday.to_owned(),
        ClockDateMode::DateWeekday => format!("{:02}/{:02} {weekday}", parts.month, parts.day),
    };
    let full = if date.is_empty() {
        time.clone()
    } else {
        format!("{date} {time}")
    };
    ClockChipFormatted {
        date,
        time,
        full,
        period,
        digits,
        period_first,
    }
}

pub fn ms_until_next_tick(now_ms: u64, seconds: bool) -> u64 {
    let step = if seconds { 1_000 } else { 60_000 };
    let rem = step - (now_ms % step);
    if rem < 50 { rem + step } else { rem }
}
