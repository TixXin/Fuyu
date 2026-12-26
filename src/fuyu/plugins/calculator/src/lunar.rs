use crate::dates::{DAY_MS, civil_from_ms, days_from_civil, days_in_month, ms_from_civil};

const LUNAR_MIN_YEAR: i32 = 1900;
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

const STEMS: [&str; 10] = ["甲", "乙", "丙", "丁", "戊", "己", "庚", "辛", "壬", "癸"];
const BRANCHES: [&str; 12] = ["子", "丑", "寅", "卯", "辰", "巳", "午", "未", "申", "酉", "戌", "亥"];
const MONTH_NAMES: [&str; 12] = [
    "正月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "冬月", "腊月",
];
const DAY_NAMES: [&str; 30] = [
    "初一", "初二", "初三", "初四", "初五", "初六", "初七", "初八", "初九", "初十",
    "十一", "十二", "十三", "十四", "十五", "十六", "十七", "十八", "十九", "二十",
    "廿一", "廿二", "廿三", "廿四", "廿五", "廿六", "廿七", "廿八", "廿九", "三十",
];
const SIGN_STARTS: [(u32, u32); 12] = [
    (1, 20),
    (2, 19),
    (3, 21),
    (4, 20),
    (5, 21),
    (6, 22),
    (7, 23),
    (8, 23),
    (9, 23),
    (10, 24),
    (11, 23),
    (12, 22),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lunar {
    pub year: i32,
    pub year_name: String,
    pub month: String,
    pub day: String,
    pub branch: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Age {
    pub years: i32,
    pub nominal: i32,
    pub days_lived: i64,
    pub next_birthday: i64,
    pub days_to_birthday: i64,
    pub zodiac: usize,
    pub sign: usize,
}

fn month_days(info: u32, month: u32) -> i64 {
    if (info & (0x1_0000 >> month)) != 0 { 30 } else { 29 }
}

fn leap_days(info: u32) -> i64 {
    if (info & 0xf) != 0 {
        if (info & 0x1_0000) != 0 { 30 } else { 29 }
    } else {
        0
    }
}

fn year_days(info: u32) -> i64 {
    let mut total = leap_days(info);
    for m in 1..=12 {
        total += month_days(info, m);
    }
    total
}

fn make_lunar(year: i32, month: u32, day: u32, leap: bool) -> Lunar {
    let stem = (year - 4).rem_euclid(10) as usize;
    let branch = (year - 4).rem_euclid(12) as usize;
    let year_name = format!("{}{}", STEMS[stem], BRANCHES[branch]);
    let base_month = MONTH_NAMES.get((month - 1) as usize).copied().unwrap_or("");
    let month_text = if leap { format!("闰{base_month}") } else { base_month.to_owned() };
    let day_text = DAY_NAMES
        .get(day.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("")
        .to_owned();
    Lunar { year, year_name, month: month_text, day: day_text, branch }
}

pub fn lunar_of(at_ms: i64) -> Option<Lunar> {
    let base_days = days_from_civil(1900, 1, 31);
    let mut offset = at_ms.div_euclid(DAY_MS) - base_days;
    if offset < 0 {
        return None;
    }
    let mut idx = 0;
    while idx < LUNAR_YEARS.len() {
        let yd = year_days(LUNAR_YEARS[idx]);
        if offset < yd {
            break;
        }
        offset -= yd;
        idx += 1;
    }
    let &info = LUNAR_YEARS.get(idx)?;
    let year = LUNAR_MIN_YEAR + idx as i32;
    let leap = info & 0xf;
    for month in 1..=12 {
        let days = month_days(info, month);
        if offset < days {
            return Some(make_lunar(year, month, (offset + 1) as u32, false));
        }
        offset -= days;
        if month == leap {
            let ldays = leap_days(info);
            if offset < ldays {
                return Some(make_lunar(year, month, (offset + 1) as u32, true));
            }
            offset -= ldays;
        }
    }
    None
}

pub fn lunar_year(at_ms: i64) -> i32 {
    lunar_of(at_ms).map_or_else(|| civil_from_ms(at_ms).0, |lunar| lunar.year)
}

pub fn zodiac_index(at_ms: i64) -> usize {
    lunar_of(at_ms).map_or_else(
        || (civil_from_ms(at_ms).0 - 4).rem_euclid(12) as usize,
        |lunar| lunar.branch,
    )
}

pub fn sign_index(at_ms: i64) -> usize {
    let (_, month, day) = civil_from_ms(at_ms);
    let idx = month.saturating_sub(1) as usize;
    let start_day = SIGN_STARTS.get(idx).map_or(20, |pair| pair.1);
    if day >= start_day { idx } else { (idx + 11) % 12 }
}

fn birthday_in(year: i32, birth_month: u32, birth_day: u32) -> i64 {
    let last_day = days_in_month(year, birth_month);
    ms_from_civil(year, birth_month, birth_day.min(last_day))
}

pub fn age_of(birth_ms: i64, today_ms: i64) -> Option<Age> {
    if birth_ms > today_ms {
        return None;
    }
    let (by, bm, bd) = civil_from_ms(birth_ms);
    let (ty, _, _) = civil_from_ms(today_ms);
    let mut years = ty - by;
    if birthday_in(ty, bm, bd) > today_ms {
        years -= 1;
    }
    let mut next = birthday_in(ty, bm, bd);
    if next < today_ms {
        next = birthday_in(ty + 1, bm, bd);
    }
    Some(Age {
        years,
        nominal: lunar_year(today_ms) - lunar_year(birth_ms) + 1,
        days_lived: (today_ms - birth_ms) / DAY_MS,
        next_birthday: next,
        days_to_birthday: (next - today_ms) / DAY_MS,
        zodiac: zodiac_index(birth_ms),
        sign: sign_index(birth_ms),
    })
}
