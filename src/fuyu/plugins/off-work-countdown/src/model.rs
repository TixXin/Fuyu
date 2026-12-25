use fuyu_plugin::Env;
use serde::{Deserialize, Serialize};

pub const DEFAULT_WORK_START: &str = "09:00";
pub const DEFAULT_WORK_END: &str = "18:00";
pub const DEFAULT_LUNCH_START: &str = "12:00";
pub const DEFAULT_LUNCH_END: &str = "13:30";
pub const DEFAULT_ANCHOR: &str = "2026-01-05";
pub const DEFAULT_PAYDAY_DAY: u8 = 15;
pub const DEFAULT_MONTHLY_SALARY: f64 = 10_000.0;
pub const MAX_MONTHLY_SALARY: f64 = 10_000_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RestMode {
    #[default]
    Double,
    Single,
    Alternate,
}

impl RestMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "double" => Some(Self::Double),
            "single" => Some(Self::Single),
            "alternate" => Some(Self::Alternate),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Double => "double",
            Self::Single => "single",
            Self::Alternate => "alternate",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaydayAdjust {
    #[default]
    Before,
    After,
    None,
}

impl PaydayAdjust {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "before" => Some(Self::Before),
            "after" => Some(Self::After),
            "none" => Some(Self::None),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
            Self::None => "none",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarStyle {
    #[default]
    Compact,
    Icon,
    Label,
}

impl BarStyle {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "compact" => Some(Self::Compact),
            "icon" => Some(Self::Icon),
            "label" => Some(Self::Label),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Icon => "icon",
            Self::Label => "label",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurrencySymbol {
    #[default]
    Cny,
    Usd,
    Eur,
    Gbp,
}

impl CurrencySymbol {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "¥" => Some(Self::Cny),
            "$" => Some(Self::Usd),
            "€" => Some(Self::Eur),
            "£" => Some(Self::Gbp),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cny => "¥",
            Self::Usd => "$",
            Self::Eur => "€",
            Self::Gbp => "£",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HolidayDay {
    pub date: String,
    pub name: String,
    pub off: bool,
}

impl Default for HolidayDay {
    fn default() -> Self {
        Self { date: String::new(), name: String::new(), off: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShiftProblem {
    InvalidClock,
    SameStartEnd,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OffWorkSettings {
    pub work_start: String,
    pub work_end: String,
    pub lunch_enabled: bool,
    pub lunch_start: String,
    pub lunch_end: String,
    pub show_lunch_countdown: bool,
    pub rest_mode: RestMode,
    pub big_week_anchor: String,
    pub use_holidays: bool,
    pub payday_enabled: bool,
    pub payday_day: u8,
    pub payday_adjust: PaydayAdjust,
    pub show_earnings: bool,
    pub monthly_salary: f64,
    pub currency_symbol: CurrencySymbol,
    pub show_in_bar: bool,
    pub bar_style: BarStyle,
    pub show_seconds: bool,
    pub off_work_bubble: bool,
}

impl Default for OffWorkSettings {
    fn default() -> Self {
        Self {
            work_start: DEFAULT_WORK_START.to_owned(),
            work_end: DEFAULT_WORK_END.to_owned(),
            lunch_enabled: true,
            lunch_start: DEFAULT_LUNCH_START.to_owned(),
            lunch_end: DEFAULT_LUNCH_END.to_owned(),
            show_lunch_countdown: true,
            rest_mode: RestMode::Double,
            big_week_anchor: DEFAULT_ANCHOR.to_owned(),
            use_holidays: true,
            payday_enabled: true,
            payday_day: DEFAULT_PAYDAY_DAY,
            payday_adjust: PaydayAdjust::Before,
            show_earnings: false,
            monthly_salary: DEFAULT_MONTHLY_SALARY,
            currency_symbol: CurrencySymbol::Cny,
            show_in_bar: true,
            bar_style: BarStyle::Compact,
            show_seconds: false,
            off_work_bubble: false,
        }
    }
}

impl OffWorkSettings {
    pub fn read(env: &Env) -> Self {
        let base = Self::default();
        let raw_start = read_string(env, "workStart", &base.work_start);
        let raw_end = read_string(env, "workEnd", &base.work_end);
        let lunch_start = clean_clock(&read_string(env, "lunchStart", &base.lunch_start), &base.lunch_start);
        let lunch_end = clean_clock(&read_string(env, "lunchEnd", &base.lunch_end), &base.lunch_end);
        let big_week_anchor = clean_date(&read_string(env, "bigWeekAnchor", &base.big_week_anchor), &base.big_week_anchor);
        let rest_mode = RestMode::parse(&env.setting::<String>("restMode")).unwrap_or(base.rest_mode);
        let payday_adjust = PaydayAdjust::parse(&env.setting::<String>("paydayAdjust")).unwrap_or(base.payday_adjust);
        let bar_style = BarStyle::parse(&env.setting::<String>("barStyle")).unwrap_or(base.bar_style);
        let currency_symbol = CurrencySymbol::parse(&env.setting::<String>("currencySymbol")).unwrap_or(base.currency_symbol);
        let payday_day = read_payday_day(env, base.payday_day);
        let monthly_salary = read_salary(env, base.monthly_salary);
        Self {
            work_start: raw_start,
            work_end: raw_end,
            lunch_enabled: read_bool(env, "lunchEnabled", base.lunch_enabled),
            lunch_start,
            lunch_end,
            show_lunch_countdown: read_bool(env, "showLunchCountdown", base.show_lunch_countdown),
            rest_mode,
            big_week_anchor,
            use_holidays: read_bool(env, "useHolidays", base.use_holidays),
            payday_enabled: read_bool(env, "paydayEnabled", base.payday_enabled),
            payday_day,
            payday_adjust,
            show_earnings: read_bool(env, "showEarnings", base.show_earnings),
            monthly_salary,
            currency_symbol,
            show_in_bar: read_bool(env, "showInBar", base.show_in_bar),
            bar_style,
            show_seconds: read_bool(env, "showSeconds", base.show_seconds),
            off_work_bubble: read_bool(env, "offWorkBubble", base.off_work_bubble),
        }
    }

    pub fn validate_shift(&self) -> Result<(u32, u32), ShiftProblem> {
        let start = parse_clock_minutes(&self.work_start).ok_or(ShiftProblem::InvalidClock)?;
        let end = parse_clock_minutes(&self.work_end).ok_or(ShiftProblem::InvalidClock)?;
        if start == end {
            return Err(ShiftProblem::SameStartEnd);
        }
        Ok((start, end))
    }
}

fn read_bool(env: &Env, key: &str, fallback: bool) -> bool {
    env.setting::<Option<bool>>(key).unwrap_or(fallback)
}

fn read_string(env: &Env, key: &str, fallback: &str) -> String {
    match env.setting::<Option<String>>(key) {
        Some(value) if !value.trim().is_empty() => value.trim().to_owned(),
        _ => fallback.to_owned(),
    }
}

fn read_payday_day(env: &Env, fallback: u8) -> u8 {
    match env.setting::<Option<f64>>("paydayDay") {
        Some(value) => clean_payday_day(value, fallback),
        None => fallback,
    }
}

fn read_salary(env: &Env, fallback: f64) -> f64 {
    match env.setting::<Option<f64>>("monthlySalary") {
        Some(value) => clean_salary(value, fallback),
        None => fallback,
    }
}

pub fn parse_clock_minutes(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return None;
    }
    let hour = parse_two_digits(bytes[0], bytes[1])?;
    let minute = parse_two_digits(bytes[3], bytes[4])?;
    if hour > 23 || minute > 59 {
        return None;
    }
    Some(u32::from(hour) * 60 + u32::from(minute))
}

pub fn clean_clock(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if parse_clock_minutes(trimmed).is_some() { trimmed.to_owned() } else { fallback.to_owned() }
}

pub fn parse_date_key(raw: &str) -> Option<(i32, u8, u8)> {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i32 = trimmed[0..4].parse().ok()?;
    let month = parse_two_digits(bytes[5], bytes[6])?;
    let day = parse_two_digits(bytes[8], bytes[9])?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    if day > days_in_month(year, month) {
        return None;
    }
    Some((year, month, day))
}

pub fn clean_date(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if parse_date_key(trimmed).is_some() { trimmed.to_owned() } else { fallback.to_owned() }
}

pub fn clean_payday_day(raw: f64, fallback: u8) -> u8 {
    if !raw.is_finite() {
        return fallback;
    }
    let rounded = raw.round();
    if rounded < 1.0 {
        return 1;
    }
    if rounded > 31.0 {
        return 31;
    }
    rounded as u8
}

pub fn clean_salary(raw: f64, fallback: f64) -> f64 {
    if !raw.is_finite() || raw < 0.0 {
        return fallback;
    }
    ((raw.min(MAX_MONTHLY_SALARY)) * 100.0).round() / 100.0
}

pub fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            if leap { 29 } else { 28 }
        }
        _ => 30,
    }
}

fn parse_two_digits(hi: u8, lo: u8) -> Option<u8> {
    if !hi.is_ascii_digit() || !lo.is_ascii_digit() {
        return None;
    }
    Some((hi - b'0') * 10 + (lo - b'0'))
}
