use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::pieces::{fields, items};
use fuyu_system_base::timer::{Pace, TURN_BYTES, Timer};
use fuyu_system_legacy::{Legacy, Wanted};
use serde_json::Value;

use crate::days::parse_day_key;
use crate::model::{
    DEFAULT_WATER_GOAL, HABIT_NAME_MAX, MAX_CUPS, MAX_HABITS, NOTE_MAX, clean_water_goal,
    truncate_chars,
};
use crate::sun::is_city_id;

pub const DAILY_WIDGETS_KEY: &str = "fuyu-daily-widgets";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OldDaily {
    pub water: BTreeMap<String, u32>,
    pub habits: BTreeMap<String, Vec<u8>>,
    pub checkins: BTreeSet<String>,
    pub note: String,
    pub habit_names: Option<Vec<String>>,
    pub sun_city: Option<String>,
    pub water_goal: u32,
}

impl Default for OldDaily {
    fn default() -> Self {
        Self {
            water: BTreeMap::new(),
            habits: BTreeMap::new(),
            checkins: BTreeSet::new(),
            note: String::new(),
            habit_names: None,
            sun_city: None,
            water_goal: DEFAULT_WATER_GOAL,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchOutcome {
    Clean,
    Incomplete,
    Damaged,
    Loaded { data: Box<OldDaily>, large: bool },
}

fn part<'a>(parts: &[(String, &'a str)], name: &str) -> Option<&'a str> {
    parts
        .iter()
        .rfind(|(known, _)| known == name)
        .map(|(_, value)| *value)
}

fn is_version_one(raw: &str) -> bool {
    match serde_json::from_str::<Value>(raw).ok() {
        Some(Value::Number(num)) => num.as_i64() == Some(1) || num.as_f64() == Some(1.0),
        _ => false,
    }
}

async fn parse_water(raw: &str, pace: &mut Pace) -> BTreeMap<String, u32> {
    let mut water = BTreeMap::new();
    let Some(entries) = fields(raw, pace).await else {
        return water;
    };
    for (day, amount_raw) in entries {
        pace.spend(day.len() + amount_raw.len()).await;
        if parse_day_key(&day).is_none() {
            continue;
        }
        if let Ok(Value::Number(num)) = serde_json::from_str::<Value>(amount_raw)
            && let Some(val) = num.as_f64()
            && val.is_finite()
            && val > 0.0
        {
            let cups = (val.round() as u64).min(u64::from(MAX_CUPS)) as u32;
            if cups > 0 {
                water.insert(day, cups);
            }
        }
    }
    water
}

async fn parse_habits(raw: &str, pace: &mut Pace) -> BTreeMap<String, Vec<u8>> {
    let mut habits = BTreeMap::new();
    let Some(entries) = fields(raw, pace).await else {
        return habits;
    };
    for (day, done_raw) in entries {
        pace.spend(day.len() + done_raw.len()).await;
        if parse_day_key(&day).is_none() {
            continue;
        }
        let Some(raw_items) = items(done_raw, pace).await else {
            continue;
        };
        let mut done = Vec::new();
        for item in raw_items {
            pace.spend(item.len()).await;
            if let Ok(Value::Number(num)) = serde_json::from_str::<Value>(item) {
                let index = num.as_i64().or_else(|| {
                    num.as_f64()
                        .filter(|val| val.is_finite() && val.fract() == 0.0)
                        .map(|val| val as i64)
                });
                if let Some(index) = index
                    && (0..MAX_HABITS as i64).contains(&index)
                {
                    done.push(index as u8);
                }
            }
        }
        done.sort_unstable();
        done.dedup();
        if !done.is_empty() {
            habits.insert(day, done);
        }
    }
    habits
}

async fn parse_checkins(raw: &str, pace: &mut Pace) -> BTreeSet<String> {
    let mut checkins = BTreeSet::new();
    let Some(raw_items) = items(raw, pace).await else {
        return checkins;
    };
    for item in raw_items {
        pace.spend(item.len()).await;
        if let Ok(day) = serde_json::from_str::<String>(item)
            && parse_day_key(&day).is_some()
        {
            checkins.insert(day);
        }
    }
    checkins
}

async fn parse_habit_names(raw: &str, pace: &mut Pace) -> Option<Vec<String>> {
    let raw_items = items(raw, pace).await?;
    let mut names = Vec::new();
    for item in raw_items {
        pace.spend(item.len()).await;
        if let Ok(name) = serde_json::from_str::<String>(item) {
            names.push(truncate_chars(&name, HABIT_NAME_MAX).0);
            if names.len() >= MAX_HABITS {
                break;
            }
        }
    }
    (!names.is_empty()).then_some(names)
}

pub async fn parse(raw: &str, timer: Arc<dyn Timer>) -> Option<OldDaily> {
    let mut pace = Pace::new(timer);
    let trimmed = raw.trim_start_matches('\u{feff}');
    let top = fields(trimmed, &mut pace).await?;
    if !is_version_one(part(&top, "version")?) {
        return None;
    }
    let mut out = OldDaily::default();
    if let Some(water_raw) = part(&top, "water") {
        out.water = parse_water(water_raw, &mut pace).await;
    }
    if let Some(habits_raw) = part(&top, "habits") {
        out.habits = parse_habits(habits_raw, &mut pace).await;
    }
    if let Some(checkins_raw) = part(&top, "checkins") {
        out.checkins = parse_checkins(checkins_raw, &mut pace).await;
    }
    if let Some(note_raw) = part(&top, "note")
        && let Ok(note) = serde_json::from_str::<String>(note_raw)
    {
        out.note = truncate_chars(&note, NOTE_MAX).0;
        pace.spend(note_raw.len()).await;
    }
    if let Some(names_raw) = part(&top, "habitNames") {
        out.habit_names = parse_habit_names(names_raw, &mut pace).await;
    }
    if let Some(city_raw) = part(&top, "sunCity")
        && let Ok(city) = serde_json::from_str::<String>(city_raw)
        && is_city_id(&city)
    {
        out.sun_city = Some(city);
    }
    if let Some(goal_raw) = part(&top, "waterGoal")
        && let Ok(Value::Number(num)) = serde_json::from_str::<Value>(goal_raw)
    {
        let goal = num
            .as_u64()
            .or_else(|| {
                num.as_f64()
                    .filter(|val| val.is_finite() && *val > 0.0 && val.fract() == 0.0)
                    .map(|val| val as u64)
            })
            .and_then(|val| u32::try_from(val).ok());
        if let Some(goal) = goal {
            out.water_goal = clean_water_goal(goal);
        }
    }
    if raw.len() >= TURN_BYTES {
        pace.rest().await;
    }
    Some(out)
}

pub async fn fetch(legacy: Arc<dyn Legacy>, timer: Arc<dyn Timer>) -> Result<FetchOutcome, Failure> {
    let wanted = Wanted {
        keys: vec![DAILY_WIDGETS_KEY.to_owned()],
    };
    let settings = legacy.settings(Caller::default(), wanted).await?;
    let Some(raw) = settings.values.get(DAILY_WIDGETS_KEY) else {
        return Ok(if settings.complete {
            FetchOutcome::Clean
        } else {
            FetchOutcome::Incomplete
        });
    };
    let large = raw.len() >= TURN_BYTES;
    match parse(raw, timer).await {
        Some(data) => Ok(FetchOutcome::Loaded {
            data: Box::new(data),
            large,
        }),
        None => Ok(FetchOutcome::Damaged),
    }
}
