use serde::{Deserialize, Serialize};

use crate::day;

pub const LUNAR_MIN_YEAR: i32 = 1900;
pub const LUNAR_MAX_YEAR: i32 = 2100;
const LUNAR_BASE_DAY: i32 = -25_537;

const LUNAR_YEARS: [u32; 201] = [
    0x04bd8, 0x04ae0, 0x0a570, 0x054d5, 0x0d260, 0x0d950, 0x16554, 0x056a0, 0x09ad0, 0x055d2,
    0x04ae0, 0x0a5b6, 0x0a4d0, 0x0d250, 0x1d255, 0x0b540, 0x0d6a0, 0x0ada2, 0x095b0, 0x14977,
    0x04970, 0x0a4b0, 0x0b4b5, 0x06a50, 0x06d40, 0x1ab54, 0x02b60, 0x09570, 0x052f2, 0x04970,
    0x06566, 0x0d4a0, 0x0ea50, 0x16a95, 0x05ad0, 0x02b60, 0x186e3, 0x092e0, 0x1c8d7, 0x0c950,
    0x0d4a0, 0x1d8a6, 0x0b550, 0x056a0, 0x1a5b4, 0x025d0, 0x092d0, 0x0d2b2, 0x0a950, 0x0b557,
    0x06ca0, 0x0b550, 0x15355, 0x04da0, 0x0a5b0, 0x14573, 0x052b0, 0x0a9a8, 0x0e950, 0x06aa0,
    0x0aea6, 0x0ab50, 0x04b60, 0x0aae4, 0x0a570, 0x05260, 0x0f263, 0x0d950, 0x05b57, 0x056a0,
    0x096d0, 0x04dd5, 0x04ad0, 0x0a4d0, 0x0d4d4, 0x0d250, 0x0d558, 0x0b540, 0x0b6a0, 0x195a6,
    0x095b0, 0x049b0, 0x0a974, 0x0a4b0, 0x0b27a, 0x06a50, 0x06d40, 0x0af46, 0x0ab60, 0x09570,
    0x04af5, 0x04970, 0x064b0, 0x074a3, 0x0ea50, 0x06b58, 0x05ac0, 0x0ab60, 0x096d5, 0x092e0,
    0x0c960, 0x0d954, 0x0d4a0, 0x0da50, 0x07552, 0x056a0, 0x0abb7, 0x025d0, 0x092d0, 0x0cab5,
    0x0a950, 0x0b4a0, 0x0baa4, 0x0ad50, 0x055d9, 0x04ba0, 0x0a5b0, 0x15176, 0x052b0, 0x0a930,
    0x07954, 0x06aa0, 0x0ad50, 0x05b52, 0x04b60, 0x0a6e6, 0x0a4e0, 0x0d260, 0x0ea65, 0x0d530,
    0x05aa0, 0x076a3, 0x096d0, 0x04afb, 0x04ad0, 0x0a4d0, 0x1d0b6, 0x0d250, 0x0d520, 0x0dd45,
    0x0b5a0, 0x056d0, 0x055b2, 0x049b0, 0x0a577, 0x0a4b0, 0x0aa50, 0x1b255, 0x06d20, 0x0ada0,
    0x14b63, 0x09370, 0x049f8, 0x04970, 0x064b0, 0x168a6, 0x0ea50, 0x06b20, 0x1a6c4, 0x0aae0,
    0x092e0, 0x0d2e3, 0x0c960, 0x0d557, 0x0d4a0, 0x0da50, 0x05d55, 0x056a0, 0x0a6d0, 0x055d4,
    0x052d0, 0x0a9b8, 0x0a950, 0x0b4a0, 0x0b6a6, 0x0ad50, 0x055a0, 0x0aba4, 0x0a5b0, 0x052b0,
    0x0b273, 0x06930, 0x07337, 0x06aa0, 0x0ad50, 0x14b55, 0x04b60, 0x0a570, 0x054e4, 0x0d160,
    0x0e968, 0x0d520, 0x0daa0, 0x16aa6, 0x056d0, 0x04ae0, 0x0a9d4, 0x0a2d0, 0x0d150, 0x0f252,
    0x0d520,
];

const MONTH_NAMES: [&str; 12] = ["正月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "冬月", "腊月"];
const DAY_DIGITS: [&str; 11] = ["", "一", "二", "三", "四", "五", "六", "七", "八", "九", "十"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LunarDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub leap: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn month_days_info(info: u32, month: u32) -> u32 {
    if (info & (0x10000 >> month)) != 0 { 30 } else { 29 }
}

fn leap_days_info(info: u32) -> u32 {
    if (info & 0xf) != 0 {
        if (info & 0x10000) != 0 { 30 } else { 29 }
    } else {
        0
    }
}

fn year_days_info(info: u32) -> u32 {
    let mut days = leap_days_info(info);
    for month in 1..=12 {
        days += month_days_info(info, month);
    }
    days
}

pub fn leap_month(year: i32) -> u32 {
    if !(LUNAR_MIN_YEAR..=LUNAR_MAX_YEAR).contains(&year) {
        return 0;
    }
    LUNAR_YEARS[(year - LUNAR_MIN_YEAR) as usize] & 0xf
}

pub fn month_days(year: i32, month: u32, leap: bool) -> u32 {
    if !(LUNAR_MIN_YEAR..=LUNAR_MAX_YEAR).contains(&year) || !(1..=12).contains(&month) {
        return 0;
    }
    let info = LUNAR_YEARS[(year - LUNAR_MIN_YEAR) as usize];
    if leap {
        if (info & 0xf) == month { leap_days_info(info) } else { 0 }
    } else {
        month_days_info(info, month)
    }
}

pub fn solar_to_lunar(date: &str) -> Option<LunarDate> {
    let mut offset = day::number(date)? - LUNAR_BASE_DAY;
    if offset < 0 {
        return None;
    }
    let mut index = 0usize;
    while index < LUNAR_YEARS.len() {
        let total = i32::try_from(year_days_info(LUNAR_YEARS[index])).unwrap_or(0);
        if offset < total {
            break;
        }
        offset -= total;
        index += 1;
    }
    if index >= LUNAR_YEARS.len() {
        return None;
    }
    let info = LUNAR_YEARS[index];
    let leap = info & 0xf;
    let year = LUNAR_MIN_YEAR + i32::try_from(index).unwrap_or(0);
    for month in 1..=12 {
        let days = i32::try_from(month_days_info(info, month)).unwrap_or(0);
        if offset < days {
            return Some(LunarDate { year, month, day: u32::try_from(offset + 1).unwrap_or(1), leap: false });
        }
        offset -= days;
        if month == leap {
            let ldays = i32::try_from(leap_days_info(info)).unwrap_or(0);
            if offset < ldays {
                return Some(LunarDate { year, month, day: u32::try_from(offset + 1).unwrap_or(1), leap: true });
            }
            offset -= ldays;
        }
    }
    None
}

pub fn lunar_to_solar(year: i32, month: u32, day_num: u32, leap: bool, strict_leap: bool) -> Option<String> {
    if !(LUNAR_MIN_YEAR..=LUNAR_MAX_YEAR).contains(&year) || !(1..=12).contains(&month) || !(1..=30).contains(&day_num) {
        return None;
    }
    let index = (year - LUNAR_MIN_YEAR) as usize;
    let mut offset: i32 = 0;
    for &info in &LUNAR_YEARS[..index] {
        offset += i32::try_from(year_days_info(info)).unwrap_or(0);
    }
    let info = LUNAR_YEARS[index];
    let year_leap = info & 0xf;
    for m in 1..month {
        offset += i32::try_from(month_days_info(info, m)).unwrap_or(0);
        if m == year_leap {
            offset += i32::try_from(leap_days_info(info)).unwrap_or(0);
        }
    }
    let max_days = if leap {
        if year_leap == month {
            offset += i32::try_from(month_days_info(info, month)).unwrap_or(0);
            leap_days_info(info)
        } else if strict_leap {
            return None;
        } else {
            month_days_info(info, month)
        }
    } else {
        month_days_info(info, month)
    };
    let clamped = day_num.min(max_days);
    offset += i32::try_from(clamped.saturating_sub(1)).unwrap_or(0);
    Some(day::format(LUNAR_BASE_DAY + offset))
}

pub fn normalize(date: LunarDate) -> Option<LunarDate> {
    if !(LUNAR_MIN_YEAR..=LUNAR_MAX_YEAR).contains(&date.year) || !(1..=12).contains(&date.month) || date.day < 1 {
        return None;
    }
    let max_days = month_days(date.year, date.month, date.leap);
    if max_days == 0 || date.day > max_days {
        return None;
    }
    Some(date)
}

pub fn day_name(day_num: u32, zh: bool) -> String {
    if !zh {
        return format!("{day_num:02}");
    }
    match day_num {
        1..=10 => format!("初{}", DAY_DIGITS[day_num as usize]),
        11..=19 => format!("十{}", DAY_DIGITS[(day_num - 10) as usize]),
        20 => "二十".to_owned(),
        21..=29 => format!("廿{}", DAY_DIGITS[(day_num - 20) as usize]),
        _ => "三十".to_owned(),
    }
}

pub fn month_name(month: u32, leap: bool, zh: bool) -> String {
    if !zh {
        return if leap { format!("Leap M{month:02}") } else { format!("M{month:02}") };
    }
    let base = MONTH_NAMES.get(month.saturating_sub(1) as usize).copied().unwrap_or("");
    if leap { format!("闰{base}") } else { base.to_owned() }
}

pub fn format_date(lunar: LunarDate, zh: bool, with_year: bool) -> String {
    if zh {
        let base = format!("{}{}", month_name(lunar.month, lunar.leap, true), day_name(lunar.day, true));
        return if with_year { format!("农历{}年{base}", lunar.year) } else { format!("农历{base}") };
    }
    let leap = if lunar.leap { "Leap " } else { "" };
    let md = format!("{leap}{:02}-{:02}", lunar.month, lunar.day);
    if with_year { format!("Lunar {}-{md}", lunar.year) } else { format!("Lunar {md}") }
}
