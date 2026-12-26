use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::pieces::Text;
use fuyu_system_base::timer::Pace;
use fuyu_system_base::{Bytes, Content};
use serde_json::{Map, Value};

use crate::model::{City, Entry, Forecast, Source, clock_minutes, coords_id, keep_unique};
use crate::services::{Fs, FsRead, Legacy};
use crate::shelf::Shelf;
use crate::web::{Web, number, part, parts, raw, words};

const FOLDER: &str = "plugins-v3/data/@fuyu/weather";
const PIECE: u64 = 512 << 10;
const MOST_BYTES: u64 = 8 << 20;
const PLAIN: [&str; 11] = [
    "autoFallback", "showFeels", "showHumidity", "showWind", "showPop", "showSunUv", "showAqi", "showOnBar", "rainAlert",
    "extremeAlert", "quietHours",
];
const PICKED: [(&str, &[&str]); 5] = [
    ("weatherSource", &["auto", "nmc", "open-meteo", "open-meteo-cma", "metno", "wttr"]),
    ("units", &["celsius", "fahrenheit"]),
    ("windUnit", &["kmh", "ms", "mph", "bft"]),
    ("timeFormat", &["system", "24", "12"]),
    ("barStyle", &["icon", "text", "temp"]),
];
const COUNTS: [(&str, &[u64]); 3] = [("hours", &[6, 12, 24]), ("forecastDays", &[7, 15]), ("rainLeadMinutes", &[30, 60, 120])];

#[derive(Debug, Default, PartialEq)]
pub struct Old {
    pub cities: Vec<City>,
    pub active: String,
    pub sample: bool,
    pub entries: Shelf<Entry>,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Nothing,
    Damaged,
    Loaded(Box<Old>),
}

async fn read(fs: &dyn Fs, path: String, pace: &mut Pace) -> Result<Option<String>, Failure> {
    let odd = || Failure::new(Failure::BAD_RESULT, "the old weather file cannot be read as text");
    let mut text = Text::default();
    loop {
        let request = FsRead { path: path.clone(), offset: text.read(), length: Some(PIECE), blob: false };
        match fs.read(Caller::default(), request).await {
            Ok(found) if found.size > MOST_BYTES => return Err(Failure::new(Failure::TOO_LARGE, "the old weather file is too large")),
            Ok(found) => match found.content {
                Content::Bytes(Bytes(bytes)) => {
                    pace.spend(bytes.len() / 4).await;
                    if text.add(&bytes, found.size).ok_or_else(odd)? {
                        return Ok(Some(text.done()));
                    }
                }
                Content::Text(whole) => return Ok(Some(whole)),
                _ => return Err(odd()),
            },
            Err(failure) if failure.is(Failure::NOT_FOUND) && text.read() == 0 => return Ok(None),
            Err(failure) => return Err(failure),
        }
    }
}

fn named(query: &str) -> City {
    let query = query.trim();
    City { id: format!("query:{}", query.to_ascii_lowercase()), query: query.to_owned(), name: query.to_owned(), ..City::default() }
}

fn city_of(value: &Value) -> Option<City> {
    let word = |key: &str| words(&value[key]).to_owned();
    let (query, name) = (word("query"), word("name"));
    if query.is_empty() && name.is_empty() {
        return None;
    }
    let (query, name) = match (query.is_empty(), name.is_empty()) {
        (true, _) => (name.clone(), name),
        (_, true) => (query.clone(), query),
        _ => (query, name),
    };
    let near = |key: &str, limit: f64| value[key].as_f64().filter(|found| found.abs() <= limit);
    let coords = near("latitude", 90.0).zip(near("longitude", 180.0));
    let id = match (word("id"), coords) {
        (id, _) if !id.is_empty() => id,
        (_, Some((lat, lon))) => coords_id(lat, lon),
        _ => named(&query).id,
    };
    Some(City {
        id,
        query,
        name,
        region: word("region"),
        country: word("country"),
        country_code: word("countryCode"),
        timezone: word("timezone"),
        nmc_station_id: word("nmcStationId"),
        latitude: coords.map(|found| found.0),
        longitude: coords.map(|found| found.1),
    })
}

fn config_of(text: &str) -> Option<(Old, BTreeMap<String, Value>)> {
    let Ok(Value::Object(config)) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return None;
    };
    let cities = match (config.get("cities"), config.get("city").map(words)) {
        (Some(Value::Array(all)), _) => keep_unique(all.iter().filter_map(city_of)),
        (_, Some(city)) if !city.is_empty() => vec![named(city)],
        _ => Vec::new(),
    };
    let wanted = config.get("activeCityId").map_or("", words);
    let active = cities.iter().find(|city| city.id == wanted).or(cities.first()).map(|city| city.id.clone()).unwrap_or_default();
    let sample = !cities.is_empty() && config.get("sample") == Some(&Value::Bool(true));
    let settings = settings_of(&config, !cities.is_empty());
    Some((Old { cities, active, sample, entries: Shelf::default() }, settings))
}

fn settings_of(config: &Map<String, Value>, has_city: bool) -> BTreeMap<String, Value> {
    let mut kept = BTreeMap::new();
    let mut keep = |key: &str, value: Value| drop(kept.insert(key.to_owned(), value));
    let is_first = !matches!(config.get("version").and_then(Value::as_u64), Some(2 | 3));
    for key in PLAIN {
        let was_on = is_first && matches!(key, "showOnBar" | "rainAlert");
        match config.get(key).and_then(Value::as_bool) {
            Some(on) if !was_on || has_city => keep(key, Value::Bool(on)),
            None if was_on && has_city => keep(key, Value::Bool(true)),
            _ => {}
        }
    }
    for (key, choices) in PICKED {
        if let Some(value) = config.get(key).filter(|value| choices.contains(&words(value))) {
            keep(key, value.clone());
        }
    }
    for (key, choices) in COUNTS {
        if let Some(count) = config.get(key).and_then(Value::as_u64).filter(|count| choices.contains(count)) {
            keep(key, Value::from(count));
        }
    }
    for key in ["quietStart", "quietEnd"] {
        if let Some(at) = config.get(key).and_then(|value| clock_minutes(words(value))) {
            keep(key, Value::from(format!("{:02}:{:02}", at / 60, at % 60)));
        }
    }
    if let Some(minutes) = config.get("refreshMinutes").and_then(number) {
        keep("refreshMinutes", Value::from(minutes.round().clamp(30.0, 180.0) as u64));
    }
    kept
}

fn entry_of(value: &Value) -> Option<Entry> {
    let mut forecast: Forecast = serde_json::from_str(&value["forecast"].to_string()).ok()?;
    if value["units"] == "fahrenheit" {
        forecast.to_celsius();
    }
    let time = |value: &Value| value.as_f64().map(|at| at as i64);
    let mut extreme_quiet = Shelf::default();
    for (kind, until) in value["extremeQuietUntil"].as_object().into_iter().flatten() {
        if let Some(until) = time(until) {
            extreme_quiet.put(kind, until);
        }
    }
    let by_source = Source::read(words(&value["sourceUsed"]));
    Some(Entry {
        forecast,
        source: by_source,
        fell_back: value["fallbackFrom"].is_string(),
        aqi: number(&value["aqi"]["usAqi"]).filter(|_| by_source != Some(Source::Nmc)),
        aqi_at: time(&value["aqiFetchedAt"]),
        fetched_at: time(&value["fetchedAt"])?,
        rain_quiet: time(&value["rainQuietUntil"]).unwrap_or(0),
        extreme_quiet,
    })
}

async fn entries_of(text: &str, cities: &[City], pace: &mut Pace) -> Shelf<Entry> {
    let mut found = Shelf::default();
    let Ok(top) = parts(text, pace).await else { return found };
    if raw(&top, "entries") == "null" {
        pace.spend(text.len()).await;
        let whole: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
        let query = words(&whole["city"]);
        let city = cities.iter().find(|city| !query.is_empty() && city.query == query);
        if let Some((city, entry)) = city.zip(entry_of(&whole)) {
            found.put(&city.id, entry);
        }
        return found;
    }
    let Ok(entries) = parts(raw(&top, "entries"), pace).await else { return found };
    for city in cities {
        let by_coords = city.coords().map(|(lat, lon)| coords_id(lat, lon)).unwrap_or_default();
        for key in [&city.id, &by_coords, &named(&city.query).id] {
            if let Some(entry) = entry_of(&part(&entries, key, pace).await) {
                found.put(&city.id, entry);
                break;
            }
        }
    }
    found
}

pub async fn fetch(legacy: Arc<dyn Legacy>, fs: Arc<dyn Fs>, web: Web) -> Result<Outcome, Failure> {
    let Some(home) = legacy.home(Caller::default(), ()).await?.path.filter(|home| !home.is_empty()) else {
        return Ok(Outcome::Nothing);
    };
    let folder = format!("{}/{FOLDER}", home.replace('\\', "/").trim_end_matches('/'));
    let mut pace = web.pace();
    let mut damaged = false;
    for name in ["config.json", "config.json.bak"] {
        let Some(text) = read(&*fs, format!("{folder}/{name}"), &mut pace).await? else { continue };
        pace.spend(text.len()).await;
        let Some((mut old, settings)) = config_of(&text) else {
            damaged = true;
            continue;
        };
        if !settings.is_empty() {
            legacy.adopt_settings(Caller::default(), settings).await?;
        }
        if let Ok(Some(cache)) = read(&*fs, format!("{folder}/cache.json"), &mut pace).await {
            old.entries = entries_of(&cache, &old.cities, &mut pace).await;
        }
        return Ok(Outcome::Loaded(Box::new(old)));
    }
    Ok(if damaged { Outcome::Damaged } else { Outcome::Nothing })
}
