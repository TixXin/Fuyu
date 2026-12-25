use std::collections::BTreeSet;

use fuyu_plugin::Env;
use serde::{Deserialize, Serialize};

use crate::cities::derive_names;
use crate::zone::{MAX_ZONE_LEN, canonical_zone, is_valid_time_zone};

pub const MAX_CITIES: usize = 24;
pub const MAX_NAME: usize = 24;
pub const MAX_CODE: usize = 4;
pub const WIDGET_ROW_HEIGHT: u32 = 40;
pub const WIDGET_MAX_ROWS: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldCity {
    pub id: String,
    pub time_zone: String,
    pub label_zh: String,
    pub label_en: String,
    pub short_code: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeFormat {
    #[default]
    System,
    H24,
    H12,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DateMode {
    #[default]
    Relative,
    Always,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffMode {
    #[default]
    Long,
    Short,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BarStyle {
    #[default]
    Name,
    Code,
    Time,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClockFormat {
    System,
    #[default]
    H24,
    H12,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClockDateMode {
    #[default]
    None,
    Short,
    Weekday,
    DateWeekday,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClockClickAction {
    #[default]
    Calendar,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClockPeriodSize {
    #[default]
    Same,
    Medium,
    Small,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub show_page: bool,
    pub time_format: TimeFormat,
    pub show_seconds: bool,
    pub date_mode: DateMode,
    pub diff_mode: DiffMode,
    pub show_day_night: bool,
    pub show_time_zone: bool,
    pub show_local: bool,
    pub show_in_bar: bool,
    pub bar_style: BarStyle,
    pub show_hover: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            show_page: true,
            time_format: TimeFormat::System,
            show_seconds: false,
            date_mode: DateMode::Relative,
            diff_mode: DiffMode::Long,
            show_day_night: true,
            show_time_zone: false,
            show_local: false,
            show_in_bar: true,
            bar_style: BarStyle::Name,
            show_hover: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClockPrefs {
    pub show_in_bar: bool,
    pub format: ClockFormat,
    pub show_seconds: bool,
    pub date_mode: ClockDateMode,
    pub click_action: ClockClickAction,
    pub period_size: ClockPeriodSize,
}

impl Default for ClockPrefs {
    fn default() -> Self {
        Self {
            show_in_bar: false,
            format: ClockFormat::H24,
            show_seconds: false,
            date_mode: ClockDateMode::None,
            click_action: ClockClickAction::Calendar,
            period_size: ClockPeriodSize::Same,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddError {
    InvalidZone(String),
    Full,
}

impl TimeFormat {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "24" => Self::H24,
            "12" => Self::H12,
            _ => Self::System,
        }
    }
}

impl DateMode {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "always" => Self::Always,
            "none" => Self::None,
            _ => Self::Relative,
        }
    }
}

impl DiffMode {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "short" => Self::Short,
            "none" => Self::None,
            _ => Self::Long,
        }
    }
}

impl BarStyle {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "code" => Self::Code,
            "time" => Self::Time,
            _ => Self::Name,
        }
    }
}

impl ClockFormat {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "system" => Self::System,
            "12h" => Self::H12,
            _ => Self::H24,
        }
    }
}

impl ClockDateMode {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "short" => Self::Short,
            "weekday" => Self::Weekday,
            "dateWeekday" => Self::DateWeekday,
            _ => Self::None,
        }
    }
}

impl ClockClickAction {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "none" => Self::None,
            _ => Self::Calendar,
        }
    }
}

impl ClockPeriodSize {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "medium" => Self::Medium,
            "small" => Self::Small,
            _ => Self::Same,
        }
    }
}

impl Settings {
    pub fn from_env(env: &Env) -> Self {
        let time_format: String = env.setting("timeFormat");
        let date_mode: String = env.setting("dateMode");
        let diff_mode: String = env.setting("diffMode");
        let bar_style: String = env.setting("barStyle");
        Self {
            show_page: env.setting("showPage"),
            time_format: TimeFormat::parse(&time_format),
            show_seconds: env.setting("showSeconds"),
            date_mode: DateMode::parse(&date_mode),
            diff_mode: DiffMode::parse(&diff_mode),
            show_day_night: env.setting("showDayNight"),
            show_time_zone: env.setting("showTimeZone"),
            show_local: env.setting("showLocal"),
            show_in_bar: env.setting("showInBar"),
            bar_style: BarStyle::parse(&bar_style),
            show_hover: env.setting("showHover"),
        }
    }
}

impl ClockPrefs {
    pub fn from_env(env: &Env) -> Self {
        let format: String = env.setting("clockFormat");
        let date_mode: String = env.setting("clockDateMode");
        let click_action: String = env.setting("clockClickAction");
        let period_size: String = env.setting("clockPeriodSize");
        Self {
            show_in_bar: env.setting("clockShowInBar"),
            format: ClockFormat::parse(&format),
            show_seconds: env.setting("clockShowSeconds"),
            date_mode: ClockDateMode::parse(&date_mode),
            click_action: ClockClickAction::parse(&click_action),
            period_size: ClockPeriodSize::parse(&period_size),
        }
    }
}

pub fn default_cities() -> Vec<WorldCity> {
    vec![
        WorldCity {
            id: "preset-tyo".into(),
            time_zone: "Asia/Tokyo".into(),
            label_zh: "东京".into(),
            label_en: "Tokyo".into(),
            short_code: "TYO".into(),
            pinned: true,
            name: None,
        },
        WorldCity {
            id: "preset-lon".into(),
            time_zone: "Europe/London".into(),
            label_zh: "伦敦".into(),
            label_en: "London".into(),
            short_code: "LON".into(),
            pinned: false,
            name: None,
        },
        WorldCity {
            id: "preset-nyc".into(),
            time_zone: "America/New_York".into(),
            label_zh: "纽约".into(),
            label_en: "New York".into(),
            short_code: "NYC".into(),
            pinned: false,
            name: None,
        },
    ]
}

pub fn clean_name(value: &str) -> Option<String> {
    let trimmed: String = value.trim().chars().take(MAX_NAME).collect();
    (!trimmed.is_empty()).then_some(trimmed)
}

pub fn clean_code(value: &str) -> Option<String> {
    let trimmed: String = value.trim().chars().take(MAX_CODE).collect();
    (!trimmed.is_empty()).then(|| trimmed.to_ascii_uppercase())
}

pub fn normalize_city(
    id: &str,
    time_zone: &str,
    label_zh: Option<&str>,
    label_en: Option<&str>,
    short_code: Option<&str>,
    pinned: bool,
    name: Option<&str>,
) -> Option<WorldCity> {
    let id = id.trim();
    let tz = time_zone.trim();
    if id.is_empty() || tz.len() > MAX_ZONE_LEN || !is_valid_time_zone(tz) {
        return None;
    }
    let tz = canonical_zone(tz).unwrap_or(tz);
    let (fb_zh, fb_en, fb_code) = derive_names(tz);
    Some(WorldCity {
        id: id.to_owned(),
        time_zone: tz.to_owned(),
        label_zh: label_zh.and_then(clean_name).unwrap_or(fb_zh),
        label_en: label_en.and_then(clean_name).unwrap_or(fb_en),
        short_code: short_code.and_then(clean_code).unwrap_or(fb_code),
        pinned,
        name: name.and_then(clean_name),
    })
}

pub fn tidy_cities(raw: Vec<WorldCity>) -> Vec<WorldCity> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut seen_pinned = false;
    for item in raw {
        if out.len() >= MAX_CITIES {
            break;
        }
        let Some(mut city) = normalize_city(
            &item.id,
            &item.time_zone,
            Some(&item.label_zh),
            Some(&item.label_en),
            Some(&item.short_code),
            item.pinned,
            item.name.as_deref(),
        ) else {
            continue;
        };
        if !seen.insert(city.id.clone()) {
            continue;
        }
        if city.pinned && seen_pinned {
            city.pinned = false;
        }
        if city.pinned {
            seen_pinned = true;
        }
        out.push(city);
    }
    out
}

pub fn is_duplicate(cities: &[WorldCity], time_zone: &str, label_en: &str) -> bool {
    cities
        .iter()
        .any(|city| city.time_zone.eq_ignore_ascii_case(time_zone) && city.label_en == label_en)
}

pub fn add_city(
    cities: &mut Vec<WorldCity>,
    next_id: &mut u64,
    time_zone: &str,
    label_zh: Option<&str>,
    label_en: Option<&str>,
    short_code: Option<&str>,
) -> Result<bool, AddError> {
    let tz = time_zone.trim();
    if tz.is_empty() || tz.len() > MAX_ZONE_LEN || !is_valid_time_zone(tz) {
        return Err(AddError::InvalidZone(tz.to_owned()));
    }
    let tz = canonical_zone(tz).unwrap_or(tz);
    let (fb_zh, fb_en, fb_code) = derive_names(tz);
    let zh = label_zh.and_then(clean_name).unwrap_or(fb_zh);
    let en = label_en.and_then(clean_name).unwrap_or(fb_en);
    let code = short_code.and_then(clean_code).unwrap_or(fb_code);
    if is_duplicate(cities, tz, &en) {
        return Ok(false);
    }
    if cities.len() >= MAX_CITIES {
        return Err(AddError::Full);
    }
    let mut id;
    loop {
        *next_id = next_id.saturating_add(1);
        id = format!("city-{}", *next_id);
        if !cities.iter().any(|city| city.id == id) {
            break;
        }
    }
    let pinned = cities.is_empty();
    cities.push(WorldCity {
        id,
        time_zone: tz.to_owned(),
        label_zh: zh,
        label_en: en,
        short_code: code,
        pinned,
        name: None,
    });
    Ok(true)
}

pub fn remove_city(cities: &mut Vec<WorldCity>, id: &str) -> bool {
    let before = cities.len();
    cities.retain(|city| city.id != id);
    cities.len() != before
}

pub fn focus_city(cities: &mut [WorldCity], id: &str) -> bool {
    if !cities.iter().any(|city| city.id == id) {
        return false;
    }
    for city in cities.iter_mut() {
        city.pinned = city.id == id;
    }
    true
}

pub fn move_city(cities: &mut Vec<WorldCity>, id: &str, to: usize) {
    let Some(from) = cities.iter().position(|city| city.id == id) else {
        return;
    };
    let item = cities.remove(from);
    let target = to.min(cities.len());
    cities.insert(target, item);
}

pub fn place_city(cities: &mut Vec<WorldCity>, id: &str, before: Option<&str>) {
    let Some(from) = cities.iter().position(|city| city.id == id) else {
        return;
    };
    let item = cities.remove(from);
    let target = before
        .and_then(|target_id| cities.iter().position(|city| city.id == target_id))
        .unwrap_or(cities.len());
    cities.insert(target, item);
}

pub fn shift_city(cities: &mut [WorldCity], id: &str, up: bool) {
    let Some(at) = cities.iter().position(|city| city.id == id) else {
        return;
    };
    let target = if up {
        at.checked_sub(1)
    } else {
        (at + 1 < cities.len()).then_some(at + 1)
    };
    if let Some(target) = target {
        cities.swap(at, target);
    }
}

pub fn rename_city(cities: &mut [WorldCity], id: &str, name: &str) {
    if let Some(city) = cities.iter_mut().find(|city| city.id == id) {
        city.name = clean_name(name);
    }
}

pub fn primary_city(cities: &[WorldCity]) -> Option<&WorldCity> {
    cities.iter().find(|city| city.pinned).or_else(|| cities.first())
}

pub fn city_label(city: &WorldCity, zh: bool) -> &str {
    city.name
        .as_deref()
        .unwrap_or(if zh { &city.label_zh } else { &city.label_en })
}

pub fn widget_row_limit(height: u32) -> usize {
    let fit = (height / WIDGET_ROW_HEIGHT) as usize;
    fit.clamp(1, WIDGET_MAX_ROWS)
}
