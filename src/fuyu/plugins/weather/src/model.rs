use serde::{Deserialize, Serialize};

use crate::civil::{iso_of, minutes_of};
use crate::shelf::Shelf;

pub const MAX_CITIES: usize = 8;
pub const RAIN_MM: f64 = 0.1;
pub const RAIN_QUIET_MS: i64 = 3 * 3_600_000;
pub const RAINING_QUIET_MS: i64 = 3_600_000;
pub const EXTREME_QUIET_MS: i64 = 6 * 3_600_000;
const EXTREME_WIND_KMH: f64 = 62.0;
const EXTREME_HOURS: usize = 6;
const BEAUFORT_KMH: [f64; 12] = [1.0, 6.0, 12.0, 20.0, 29.0, 39.0, 50.0, 62.0, 75.0, 89.0, 103.0, 118.0];
const KNOWN_CODES: [u16; 28] = [
    0, 1, 2, 3, 45, 48, 51, 53, 55, 56, 57, 61, 63, 65, 66, 67, 71, 73, 75, 77, 80, 81, 82, 85, 86, 95, 96, 99,
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct City {
    pub id: String,
    pub query: String,
    pub name: String,
    pub region: String,
    pub country: String,
    pub country_code: String,
    pub timezone: String,
    pub nmc_station_id: String,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

impl City {
    pub fn coords(&self) -> Option<(f64, f64)> {
        self.latitude.zip(self.longitude)
    }

    pub fn detail(&self) -> String {
        let mut parts = Vec::new();
        if !self.region.is_empty() && self.region != self.name {
            parts.push(self.region.as_str());
        }
        if !self.country.is_empty() && self.country != self.region && self.country != self.name {
            parts.push(self.country.as_str());
        }
        parts.join(" · ")
    }

    pub fn line(&self) -> String {
        match self.detail() {
            detail if detail.is_empty() => self.name.clone(),
            detail => format!("{} · {detail}", self.name),
        }
    }

    pub fn is_china(&self) -> bool {
        if !self.country_code.is_empty() {
            return self.country_code.eq_ignore_ascii_case("CN");
        }
        if !self.country.is_empty() {
            return self.country == "中国" || self.country.eq_ignore_ascii_case("china");
        }
        let near = |(lat, lon): (f64, f64)| (18.0..=54.0).contains(&lat) && (73.0..=135.0).contains(&lon);
        self.coords().is_some_and(near) && has_han(&format!("{}{}", self.name, self.region))
    }
}

pub fn has_han(text: &str) -> bool {
    text.chars().any(|c| ('\u{3400}'..='\u{9fff}').contains(&c))
}

pub fn coords_id(latitude: f64, longitude: f64) -> String {
    format!("{},{}", fixed(latitude, 4), fixed(longitude, 4))
}

pub fn fixed(value: f64, digits: u32) -> String {
    let scale = 10_u64.pow(digits);
    let scaled = (value.abs() * scale as f64).round() as u64;
    let sign = if value < 0.0 && scaled > 0 { "-" } else { "" };
    format!("{sign}{}.{:0>2$}", scaled / scale, scaled % scale, digits as usize)
}

pub fn sample_city(zh: bool) -> City {
    let (name, region, country, code, zone, station, lat, lon) = if zh {
        ("杭州", "浙江", "中国", "CN", "Asia/Shanghai", "58457", 30.2741, 120.1551)
    } else {
        ("San Francisco", "California", "United States", "US", "America/Los_Angeles", "", 37.7749, -122.4194)
    };
    City {
        id: coords_id(lat, lon),
        query: name.into(),
        name: name.into(),
        region: region.into(),
        country: country.into(),
        country_code: code.into(),
        timezone: zone.into(),
        nmc_station_id: station.into(),
        latitude: Some(lat),
        longitude: Some(lon),
    }
}

pub fn keep_unique(cities: impl IntoIterator<Item = City>) -> Vec<City> {
    let mut kept: Vec<City> = Vec::new();
    for city in cities {
        if kept.len() < MAX_CITIES && !city.id.is_empty() && !kept.iter().any(|known| known.id == city.id) {
            kept.push(city);
        }
    }
    kept
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Current {
    pub temp: f64,
    pub feels: f64,
    pub humidity: f64,
    pub wind: f64,
    pub code: u16,
    pub day: u8,
    pub mm: f64,
    pub uv: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Hour {
    pub time: String,
    pub temp: f64,
    pub pop: f64,
    pub code: u16,
    pub day: u8,
    pub wind: Option<f64>,
    pub uv: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Day {
    pub date: String,
    pub code: u16,
    pub max: f64,
    pub min: f64,
    pub pop: f64,
    pub sunrise: Option<String>,
    pub sunset: Option<String>,
    pub uv_max: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Soon {
    pub time: String,
    pub mm: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Forecast {
    pub now: String,
    pub current: Current,
    pub hourly: Vec<Hour>,
    pub daily: Vec<Day>,
    pub soon: Vec<Soon>,
}

impl Forecast {
    pub fn to_celsius(&mut self) {
        let turn = |value: &mut f64| *value = ((*value - 32.0) * 50.0 / 9.0).round() / 10.0;
        turn(&mut self.current.temp);
        turn(&mut self.current.feels);
        self.hourly.iter_mut().for_each(|hour| turn(&mut hour.temp));
        for day in &mut self.daily {
            turn(&mut day.max);
            turn(&mut day.min);
        }
    }

    pub fn after(&self, elapsed_ms: i64) -> Self {
        let mut left = self.clone();
        let Some(start) = minutes_of(&self.now).filter(|_| elapsed_ms >= 60_000) else {
            return left;
        };
        let now = iso_of(start + elapsed_ms / 60_000);
        let (today, hour) = (&now[..10], format!("{}:00", &now[..13]));
        left.hourly.retain(|item| item.time.as_str() >= hour.as_str());
        left.daily.retain(|day| day.date.as_str() >= today);
        left
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    Nmc,
    OpenMeteo,
    OpenMeteoCma,
    Metno,
    Wttr,
}

impl Source {
    pub fn read(id: &str) -> Option<Self> {
        Some(match id {
            "nmc" => Self::Nmc,
            "open-meteo" => Self::OpenMeteo,
            "open-meteo-cma" => Self::OpenMeteoCma,
            "metno" => Self::Metno,
            "wttr" => Self::Wttr,
            _ => return None,
        })
    }

    pub fn text_key(self) -> &'static str {
        match self {
            Self::Nmc => "source.nmc",
            Self::OpenMeteo => "source.openMeteo",
            Self::OpenMeteoCma => "source.openMeteoCma",
            Self::Metno => "source.metno",
            Self::Wttr => "source.wttr",
        }
    }
}

pub fn source_chain(wanted: Option<Source>, city: &City, falls_back: bool) -> Vec<Source> {
    let usual: &[Source] = if city.is_china() {
        &[Source::Nmc, Source::OpenMeteoCma, Source::Metno, Source::OpenMeteo, Source::Wttr]
    } else {
        &[Source::OpenMeteo, Source::Metno, Source::Wttr, Source::OpenMeteoCma]
    };
    match wanted {
        None => usual.to_vec(),
        Some(first) if !falls_back => vec![first],
        Some(first) => std::iter::once(first).chain(usual.iter().copied().filter(|id| *id != first)).collect(),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub forecast: Forecast,
    pub source: Option<Source>,
    pub fell_back: bool,
    pub aqi: Option<f64>,
    pub aqi_at: Option<i64>,
    pub fetched_at: i64,
    pub rain_quiet: i64,
    pub extreme_quiet: Shelf<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    NoConnection,
    Blocked,
    Source,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SourceFailure {
    pub from: &'static str,
    pub kind: Kind,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    NoPlace(String),
    Sources(Vec<SourceFailure>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Main {
    Offline,
    Unreachable,
    Blocked,
    Failed,
}

pub fn main_problem(failures: &[SourceFailure]) -> Main {
    let count = |kind: Kind| failures.iter().filter(|one| one.kind == kind).count();
    let (source, blocked) = (count(Kind::Source), count(Kind::Blocked));
    let blocked_first = failures.iter().find(|one| one.kind != Kind::NoConnection).is_some_and(|one| one.kind == Kind::Blocked);
    if source > 0 || failures.is_empty() {
        return if blocked > source || (blocked == source && blocked_first) { Main::Blocked } else { Main::Failed };
    }
    let lost = count(Kind::NoConnection);
    let starts_blocked = failures[0].kind == Kind::Blocked;
    if blocked > lost || (blocked == lost && starts_blocked) {
        Main::Blocked
    } else if failures.len() > 1 {
        Main::Offline
    } else {
        Main::Unreachable
    }
}

pub fn is_known(code: u16) -> bool {
    KNOWN_CODES.contains(&code)
}

pub fn icon_of(code: u16, day: u8) -> &'static str {
    match (code, day) {
        (0 | 1, 0) => "moon",
        (0 | 1, _) => "sun",
        (2, 0) => "cloud-moon",
        (2, _) => "cloud-sun",
        (45 | 48, _) => "cloud-fog",
        (51..=67 | 80..=82, _) => "cloud-rain",
        (71..=77 | 85 | 86, _) => "cloud-snow",
        (95..=99, _) => "cloud-lightning",
        _ => "cloudy",
    }
}

pub fn whole(value: f64) -> i64 {
    value.round() as i64
}

pub fn beaufort(kmh: f64) -> usize {
    BEAUFORT_KMH.iter().filter(|limit| kmh >= **limit).count()
}

pub fn temp_words(celsius: f64, fahrenheit: bool) -> String {
    let value = if fahrenheit { celsius * 9.0 / 5.0 + 32.0 } else { celsius };
    if value.is_finite() { format!("{}°", whole(value)) } else { "—".to_owned() }
}

pub fn aqi_key(us_aqi: f64) -> &'static str {
    match us_aqi {
        n if n <= 50.0 => "aqi.good",
        n if n <= 100.0 => "aqi.moderate",
        n if n <= 150.0 => "aqi.sensitive",
        n if n <= 200.0 => "aqi.unhealthy",
        n if n <= 300.0 => "aqi.very",
        _ => "aqi.hazardous",
    }
}

pub fn uv_key(uv: f64) -> &'static str {
    match uv {
        n if n < 3.0 => "uv.low",
        n if n < 6.0 => "uv.moderate",
        n if n < 8.0 => "uv.high",
        n if n < 11.0 => "uv.veryHigh",
        _ => "uv.extreme",
    }
}

pub fn clock_minutes(text: &str) -> Option<i64> {
    let (hour, minute) = text.trim().split_once(':')?;
    let (hour, minute) = (hour.parse::<u32>().ok()?, minute.parse::<u32>().ok()?);
    (hour < 24 && minute < 60).then(|| i64::from(hour * 60 + minute))
}

pub fn is_quiet(local_ms: i64, start: &str, end: &str) -> bool {
    let (Some(from), Some(to)) = (clock_minutes(start), clock_minutes(end)) else {
        return false;
    };
    let now = local_ms.div_euclid(60_000).rem_euclid(1_440);
    match from.cmp(&to) {
        std::cmp::Ordering::Equal => false,
        std::cmp::Ordering::Less => (from..to).contains(&now),
        std::cmp::Ordering::Greater => now >= from || now < to,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rain {
    None,
    Raining,
    Coming(String),
}

fn ahead(from: &str, to: &str) -> Option<i64> {
    Some(minutes_of(to)? - minutes_of(from)?)
}

pub fn rain_of(forecast: &Forecast, lead_minutes: i64) -> Rain {
    if forecast.current.mm >= RAIN_MM {
        return Rain::Raining;
    }
    let comes = |slot: &&Soon| slot.mm >= RAIN_MM && ahead(&forecast.now, &slot.time).is_none_or(|left| left <= lead_minutes);
    forecast.soon.iter().find(comes).map_or(Rain::None, |slot| Rain::Coming(slot.time.clone()))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hazard {
    pub kind: &'static str,
    pub now: bool,
    pub time: String,
    pub wind: Option<f64>,
}

const HAZARDS: [&str; 5] = ["storm", "freezing", "heavySnow", "heavyRain", "highWind"];

fn hazard_of(code: u16) -> Option<&'static str> {
    Some(match code {
        95 | 96 | 99 => HAZARDS[0],
        56 | 57 | 66 | 67 => HAZARDS[1],
        75 | 86 => HAZARDS[2],
        65 | 82 => HAZARDS[3],
        _ => return None,
    })
}

pub fn extreme_of(forecast: &Forecast, at_ms: i64, quiet: &Shelf<i64>) -> Option<Hazard> {
    let mut found = Vec::new();
    let mut look = |code: u16, wind: Option<f64>, now: bool, time: &str| {
        if let Some(kind) = hazard_of(code) {
            found.push(Hazard { kind, now, time: time.to_owned(), wind: None });
        }
        if let Some(wind) = wind.filter(|kmh| *kmh >= EXTREME_WIND_KMH) {
            found.push(Hazard { kind: HAZARDS[4], now, time: time.to_owned(), wind: Some(wind) });
        }
    };
    look(forecast.current.code, Some(forecast.current.wind), true, &forecast.now);
    for hour in forecast.hourly.iter().take(EXTREME_HOURS) {
        if ahead(&forecast.now, &hour.time).is_none_or(|left| left >= 0) {
            look(hour.code, hour.wind, false, &hour.time);
        }
    }
    let may_ring = |kind: &str| quiet.get(kind).is_none_or(|until| *until <= at_ms);
    let first = HAZARDS.into_iter().find(|kind| may_ring(kind) && found.iter().any(|one| one.kind == *kind))?;
    found.into_iter().find(|one| one.kind == first)
}
