use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::pieces::{Text, fields, items};
use fuyu_system_base::timer::{Pace, Timer};
use fuyu_system_base::{Bytes, Content};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::day;
use crate::lunar::{self, LunarDate};
use crate::model::{
    Book, Calendar, CountdownItem, Kind, MAX_BG_DATA_URL, MAX_ITEMS, Reminded, RepeatRule, clean_repeat_rule, clean_title,
    enforce_invariants, resolve_date, with_repeat,
};

pub const DAILY_KEY: &str = "fuyu-daily-widgets";
const FILES: [&str; 2] = ["plugins-v3/data/@fuyu/countdown/countdown.json", "plugins-v3/data/@fuyu/countdown/countdown.json.bak"];
const PIECE: u64 = 512 << 10;
const BG_MAX_WIDTH: u32 = 960;
const BG_MAX_HEIGHT: u32 = 540;
const DAILY_MAX: usize = 8;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReadReq {
    pub path: String,
    pub offset: u64,
    pub length: Option<u64>,
    pub blob: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Contents {
    pub content: Content,
    pub size: u64,
}

fuyu_plugin::service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn home(()) -> Value;
        async fn settings(Value) -> Value;
        async fn adopt_settings(BTreeMap<String, Value>) -> Value;
    }
}

fuyu_plugin::service! {
    pub trait Disk as DiskV1 = "fs/v1" {
        async fn read(ReadReq) -> Contents;
    }
}

fuyu_plugin::service! {
    pub trait Pictures as PicturesV1 = "image/v1" {
        async fn info(Value) -> Value;
        async fn run(Value) -> Value;
    }
}

#[derive(Clone, Debug, Default)]
pub struct Old {
    pub items: Vec<CountdownItem>,
    pub reminded: Reminded,
    pub sample: bool,
    pub settings: BTreeMap<String, Value>,
    pub daily_items: Vec<CountdownItem>,
    pub had_file: bool,
    pub had_big_data: bool,
}

fn unreadable() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "the old countdown file cannot be understood")
}

async fn read_file(fs: &dyn Disk, path: &str) -> Result<Option<String>, Failure> {
    let mut text = Text::default();
    loop {
        let request = ReadReq { path: path.to_owned(), offset: text.read(), length: Some(PIECE), blob: false };
        match fs.read(Caller::default(), request).await {
            Ok(Contents { content: Content::Bytes(Bytes(more)), size }) => {
                if text.add(&more, size).ok_or_else(unreadable)? {
                    return Ok(Some(text.done()));
                }
            }
            Ok(Contents { content: Content::Text(whole), .. }) => return Ok(Some(whole)),
            Ok(_) => return Err(unreadable()),
            Err(failure) if failure.code == Failure::NOT_FOUND && text.read() == 0 => return Ok(None),
            Err(failure) => return Err(failure),
        }
    }
}

fn extract_base64_payload(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if !trimmed.starts_with("data:image/") || trimmed.len() > MAX_BG_DATA_URL {
        return None;
    }
    let (meta, payload) = trimmed.split_once(',')?;
    if !meta.ends_with(";base64") {
        return None;
    }
    let clean: String = payload.chars().filter(|ch| !ch.is_ascii_whitespace()).collect();
    let valid = !clean.is_empty()
        && clean.len().is_multiple_of(4)
        && clean.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=');
    valid.then_some(clean)
}

fn safe_id_part(id: &str) -> String {
    let clean: String = id.chars().filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_').take(40).collect();
    if clean.is_empty() { "item".to_owned() } else { clean }
}

async fn persist_bg(image: &dyn Pictures, id: &str, b64: String) -> Option<String> {
    let rel = format!("backgrounds/{}-1.png", safe_id_part(id));
    let request = json!({
        "source": { "bytes": b64 },
        "steps": [{ "resize": { "width": BG_MAX_WIDTH, "height": BG_MAX_HEIGHT, "stretch": false } }],
        "format": "png",
        "output": { "file": rel }
    });
    image.run(Caller::default(), request).await.ok().map(|_| rel)
}

fn parse_lunar_value(value: &Value) -> Option<LunarDate> {
    let obj = value.as_object()?;
    let year = i32::try_from(obj.get("year")?.as_i64()?).ok()?;
    let month = u32::try_from(obj.get("month")?.as_u64()?).ok()?;
    let day_num = u32::try_from(obj.get("day")?.as_u64()?).ok()?;
    let leap = obj.get("leap").and_then(Value::as_bool).unwrap_or(false);
    lunar::normalize(LunarDate { year, month, day: day_num, leap })
}

fn parse_repeat_rule(value: &Value) -> Option<RepeatRule> {
    let obj = value.as_object()?;
    match obj.get("every")?.as_str()? {
        "month" => Some(RepeatRule::Month),
        "week" => {
            let days: Vec<u8> = obj
                .get("weekdays")?
                .as_array()?
                .iter()
                .filter_map(|v| v.as_u64().and_then(|n| u8::try_from(n).ok()))
                .collect();
            clean_repeat_rule(Some(RepeatRule::Week { weekdays: days }))
        }
        _ => None,
    }
}

fn parse_old_item(value: &Value) -> Option<(CountdownItem, Option<String>)> {
    let obj = value.as_object()?;
    let id = obj.get("id")?.as_str()?.trim();
    let title = clean_title(obj.get("title")?.as_str()?);
    if id.is_empty() || title.is_empty() {
        return None;
    }
    let calendar = match obj.get("calendar").and_then(Value::as_str) {
        Some("lunar") => Calendar::Lunar,
        _ => Calendar::Solar,
    };
    let date_raw = obj.get("date").and_then(Value::as_str).unwrap_or("");
    let lunar_raw = obj.get("lunar").and_then(parse_lunar_value);
    let (date, calendar, lunar_date) = resolve_date(calendar, date_raw, lunar_raw)?;
    let kind = match obj.get("kind").and_then(Value::as_str) {
        Some("anniversary") => Kind::Anniversary,
        _ => Kind::Countdown,
    };
    let repeat = obj.get("repeat").and_then(Value::as_bool).unwrap_or(false);
    let rule = obj.get("repeatRule").and_then(parse_repeat_rule);
    let bg_url = obj.get("backgroundDataUrl").and_then(Value::as_str).map(str::to_owned);
    let item = with_repeat(
        CountdownItem {
            id: id.to_owned(),
            title,
            date,
            calendar,
            lunar: lunar_date,
            pinned: obj.get("pinned").and_then(Value::as_bool).unwrap_or(false),
            kind,
            repeat: false,
            repeat_rule: None,
            bg_path: None,
            bg_rev: None,
        },
        repeat,
        rule,
    );
    Some((item, bg_url))
}

fn extract_setting(key: &str, raw: &str) -> Option<Value> {
    let value: Value = serde_json::from_str(raw).ok()?;
    let ok = match key {
        "order" => matches!(value.as_str(), Some("date" | "manual")),
        "pageRows" => matches!(value.as_i64(), Some(0 | 3 | 5 | 10)),
        "pastMode" => matches!(value.as_str(), Some("elapsed" | "hide" | "dim")),
        "aheadDays" => matches!(value.as_i64(), Some(1 | 3 | 7)),
        "barTarget" => matches!(value.as_str(), Some("pinned" | "nearest")),
        "barStyle" => matches!(value.as_str(), Some("days" | "icon" | "title")),
        "showDate" | "remindOnDay" | "remindAhead" | "showInBar" => value.is_boolean(),
        _ => false,
    };
    ok.then_some(value)
}

fn keep_changed(settings: &mut BTreeMap<String, Value>) {
    let defaults = json!({
        "order": "date",
        "pageRows": 5,
        "pastMode": "elapsed",
        "showDate": false,
        "remindOnDay": true,
        "remindAhead": false,
        "aheadDays": 1,
        "showInBar": true,
        "barTarget": "pinned",
        "barStyle": "days",
    });
    settings.retain(|key, value| defaults.get(key) != Some(value));
}

pub fn parse_daily_countdowns(raw: &str, today: &str) -> Vec<CountdownItem> {
    let Ok(root) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    if root.get("version").and_then(Value::as_i64) != Some(1) {
        return Vec::new();
    }
    let Some(list) = root.get("countdowns").and_then(Value::as_array) else {
        return Vec::new();
    };
    let default_year = day::parts(today).map_or(2026, |(y, _, _)| y);
    let mut out = Vec::new();
    for (idx, entry) in list.iter().take(DAILY_MAX).enumerate() {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let Some(date_raw) = obj.get("date").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        let name = clean_title(obj.get("name").and_then(Value::as_str).unwrap_or(""));
        let title = if name.is_empty() { date_raw.to_owned() } else { name };
        let is_lunar = obj.get("calendar").and_then(Value::as_str) == Some("lunar");
        let leap = obj.get("leap").and_then(Value::as_bool).unwrap_or(false);
        let yearly = date_raw.len() == 5;
        let item = if is_lunar {
            let parts: Vec<i32> = date_raw.split('-').filter_map(|p| p.parse().ok()).collect();
            let (year, month, day_num) = match parts.as_slice() {
                [y, m, d] => (*y, u32::try_from(*m).ok(), u32::try_from(*d).ok()),
                [m, d] => (default_year, u32::try_from(*m).ok(), u32::try_from(*d).ok()),
                _ => continue,
            };
            let (Some(month), Some(day_num)) = (month, day_num) else {
                continue;
            };
            let Some(solar) = lunar::lunar_to_solar(year, month, day_num, leap, !yearly) else {
                continue;
            };
            let lunar_date = LunarDate { year, month, day: day_num, leap: leap && lunar::leap_month(year) == month };
            CountdownItem {
                id: format!("daily-{idx}"),
                title,
                date: solar,
                calendar: Calendar::Lunar,
                lunar: Some(lunar_date),
                pinned: false,
                kind: Kind::Countdown,
                repeat: yearly,
                repeat_rule: None,
                bg_path: None,
                bg_rev: None,
            }
        } else {
            let full = if yearly { format!("{default_year:04}-{date_raw}") } else { date_raw.to_owned() };
            if !day::valid(&full) {
                continue;
            }
            CountdownItem {
                id: format!("daily-{idx}"),
                title,
                date: full,
                calendar: Calendar::Solar,
                lunar: None,
                pinned: false,
                kind: Kind::Countdown,
                repeat: yearly,
                repeat_rule: None,
                bg_path: None,
                bg_rev: None,
            }
        };
        out.push(item);
    }
    out
}

pub async fn parse_legacy_json(text: &str, image: Arc<dyn Pictures>, timer: Arc<dyn Timer>) -> Option<Old> {
    let mut pace = Pace::new(timer);
    let top = fields(text.trim_start_matches('\u{feff}'), &mut pace).await?;
    let mut old = Old { had_file: true, had_big_data: text.len() > 256 * 1024, ..Old::default() };
    let mut items_raw = None;
    for (key, raw) in top {
        match key.as_str() {
            "items" => items_raw = Some(raw),
            "sample" => old.sample = raw.trim() == "true",
            "reminded" => {
                if let Ok(rem) = serde_json::from_str::<Reminded>(raw) {
                    old.reminded = rem;
                }
            }
            other => {
                if let Some(val) = extract_setting(other, raw) {
                    old.settings.insert(other.to_owned(), val);
                }
            }
        }
    }
    let items_str = items_raw?;
    let entries = items(items_str, &mut pace).await?;
    let mut seen = BTreeSet::new();
    for raw in entries {
        pace.spend(raw.len()).await;
        let Ok(value) = serde_json::from_str::<Value>(raw) else {
            continue;
        };
        let Some((mut item, bg_url)) = parse_old_item(&value) else {
            continue;
        };
        if !seen.insert(item.id.clone()) {
            continue;
        }
        if let Some(url) = bg_url
            && let Some(b64) = extract_base64_payload(&url)
        {
            old.had_big_data = true;
            pace.spend(b64.len()).await;
            if let Some(path) = persist_bg(&*image, &item.id, b64).await {
                item.bg_path = Some(path);
                item.bg_rev = Some(1);
            }
        }
        old.items.push(item);
        if old.items.len() >= MAX_ITEMS {
            break;
        }
    }
    enforce_invariants(&mut old.items);
    if old.items.is_empty() {
        old.sample = false;
    }
    pace.rest().await;
    Some(old)
}

pub async fn fetch(
    legacy: Arc<dyn Legacy>,
    fs: Arc<dyn Disk>,
    image: Arc<dyn Pictures>,
    timer: Arc<dyn Timer>,
    today: String,
) -> Result<Option<Old>, Failure> {
    let settings = legacy.settings(Caller::default(), json!({ "keys": [DAILY_KEY] })).await?;
    if settings["complete"] != Value::Bool(true) {
        return Ok(None);
    }
    let daily_items = settings["values"][DAILY_KEY]
        .as_str()
        .map(|raw| parse_daily_countdowns(raw, &today))
        .unwrap_or_default();
    let home = legacy.home(Caller::default(), ()).await?;
    let Some(home) = home["path"].as_str() else {
        return Ok(Some(Old { daily_items, ..Old::default() }));
    };
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    let mut parsed = None;
    let mut damaged = false;
    for name in FILES {
        let path = format!("{home}/{name}");
        let Some(content) = read_file(&*fs, &path).await? else {
            continue;
        };
        match parse_legacy_json(&content, Arc::clone(&image), Arc::clone(&timer)).await {
            Some(found) => {
                parsed = Some(found);
                damaged = false;
                break;
            }
            None => damaged = true,
        }
    }
    if damaged {
        return Err(unreadable());
    }
    let mut old = parsed.unwrap_or_default();
    old.daily_items = daily_items;
    keep_changed(&mut old.settings);
    if !old.settings.is_empty() {
        legacy.adopt_settings(Caller::default(), old.settings.clone()).await?;
    }
    Ok(Some(old))
}

pub fn merge_into(book: &mut Book, old: Old, today: &str) -> bool {
    let had_user_items = !book.items.is_empty() && !book.sample;
    let mut brought = false;
    if old.had_file && old.items.is_empty() && !old.sample && book.sample {
        book.items.clear();
        book.sample = false;
    }
    if old.had_file && !old.items.is_empty() && (!old.sample || !had_user_items) {
        if book.sample && !old.sample {
            book.items.clear();
            book.sample = false;
        }
        let mut known: BTreeSet<String> = book.items.iter().map(|item| item.id.clone()).collect();
        let has_pin = book.items.iter().any(|item| item.pinned);
        for mut item in old.items {
            if book.items.len() >= MAX_ITEMS || !known.insert(item.id.clone()) {
                continue;
            }
            if has_pin {
                item.pinned = false;
            }
            book.items.push(item);
            brought = true;
        }
        if !had_user_items && old.sample {
            book.sample = true;
        } else if brought {
            book.sample = false;
        }
    }
    if !old.daily_items.is_empty() {
        if book.sample {
            book.items.clear();
            book.sample = false;
        }
        let mut known_keys: BTreeSet<(String, String)> =
            book.items.iter().map(|item| (item.title.clone(), item.date.clone())).collect();
        let mut known_ids: BTreeSet<String> = book.items.iter().map(|item| item.id.clone()).collect();
        for mut item in old.daily_items {
            if book.items.len() >= MAX_ITEMS {
                break;
            }
            if known_keys.contains(&(item.title.clone(), item.date.clone())) {
                continue;
            }
            if !known_ids.insert(item.id.clone()) {
                item.id = book.next_id();
            }
            if book.items.is_empty() {
                item.pinned = true;
            }
            known_keys.insert((item.title.clone(), item.date.clone()));
            book.items.push(item);
            book.sample = false;
            brought = true;
        }
    }
    book.reminded.merge_from(&old.reminded, today);
    enforce_invariants(&mut book.items);
    if !book.items.is_empty() {
        book.seeded = true;
    }
    book.imported = true;
    brought || old.had_big_data
}
