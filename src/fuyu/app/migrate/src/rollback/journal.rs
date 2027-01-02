use std::{collections::BTreeMap, io};

use rusqlite::Connection;
use serde_json::{Map, Value, json};

use super::current::{damaged, rows, tombstone};

type Document = Map<String, Value>;

pub(super) struct Todos {
    today: String,
    live: Vec<Value>,
    scheduled: Vec<Value>,
    past: BTreeMap<String, Vec<Value>>,
}

pub(super) struct Notes {
    entries: Vec<Value>,
    daily: BTreeMap<String, String>,
    gone: BTreeMap<String, u64>,
}

fn day(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let number = |range: std::ops::Range<usize>| {
        text.get(range)
            .filter(|part| part.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|part| part.parse::<u32>().ok())
    };
    let (Some(year), Some(month), Some(date)) = (number(0..4), number(5..7), number(8..10)) else {
        return false;
    };
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year.is_multiple_of(400) || (year.is_multiple_of(4) && !year.is_multiple_of(100)) => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&date)
}

fn prepare(doc: &mut Document) -> io::Result<()> {
    if doc.is_empty() {
        *doc = serde_json::from_value(json!({
            "version":2, "revision":0, "date":"", "activeTodoId":null,
            "todos":[], "scheduled":[], "archives":[], "dailyNote":""
        }))?;
    }
    if !matches!(doc.get("version").and_then(Value::as_u64), Some(1 | 2))
        || !["todos", "scheduled", "archives"].iter().all(|key| doc.get(*key).is_some_and(Value::is_array))
        || !doc.get("dailyNote").is_some_and(Value::is_string)
        || !doc.get("date").and_then(Value::as_str).is_some_and(|date| date.is_empty() || day(date))
    {
        return Err(damaged());
    }
    doc.insert("version".into(), 2.into());
    doc.entry("revision").or_insert_with(|| 0.into());
    Ok(())
}

fn archive<'a>(doc: &'a mut Document, date: &str, now: u64) -> io::Result<&'a mut Value> {
    if !day(date) {
        return Err(damaged());
    }
    let list = doc.get_mut("archives").and_then(Value::as_array_mut).ok_or_else(damaged)?;
    if let Some(index) = list.iter().position(|item| item["date"] == date) {
        return Ok(&mut list[index]);
    }
    list.push(json!({"date":date, "dailyNote":"", "todos":[], "savedAt":now, "savedToDisk":false}));
    list.last_mut().ok_or_else(damaged)
}

impl Todos {
    pub(super) fn read(db: &Connection) -> io::Result<Self> {
        let today: String = db.query_row("SELECT value FROM meta WHERE key='today'", [], |row| row.get(0))
            .map_err(io::Error::other)?;
        if !day(&today) {
            return Err(damaged());
        }
        let mut todos = Self { today, live: Vec::new(), scheduled: Vec::new(), past: BTreeMap::new() };
        let mut query = db.prepare("SELECT bucket,day,data FROM item ORDER BY bucket,day,ord").map_err(io::Error::other)?;
        let items = query.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?))
        }).map_err(io::Error::other)?;
        for item in items {
            let (bucket, date, text) = item.map_err(io::Error::other)?;
            let mut value: Value = serde_json::from_str(&text)?;
            let Some(title) = value["title"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned) else {
                return Err(damaged());
            };
            if !value["id"].as_str().is_some_and(|s| !s.trim().is_empty())
                || !value["createdAt"].is_number() || !value["completed"].is_boolean()
            {
                return Err(damaged());
            }
            value["title"] = Value::String(title);
            match bucket {
                0 => todos.live.push(value),
                1 if value["date"].as_str().is_some_and(day) => todos.scheduled.push(value),
                2 if day(&date) => todos.past.entry(date).or_default().push(value),
                _ => return Err(damaged()),
            }
        }
        Ok(todos)
    }

    pub(super) fn count(&self) -> usize {
        self.live.len() + self.scheduled.len() + self.past.values().map(Vec::len).sum::<usize>()
    }

    pub(super) fn apply(&self, doc: &mut Document, now: u64) -> io::Result<()> {
        prepare(doc)?;
        let date = doc["date"].as_str().ok_or_else(damaged)?.to_owned();
        if !date.is_empty() && date != self.today {
            let message = doc["dailyNote"].clone();
            if message != "" {
                archive(doc, &date, now)?["dailyNote"] = message;
            }
            doc.insert("dailyNote".into(), "".into());
        }
        let archives = doc.get_mut("archives").and_then(Value::as_array_mut).ok_or_else(damaged)?;
        for old in archives {
            if !old["date"].as_str().is_some_and(day) {
                return Err(damaged());
            }
            old["todos"] = json!([]);
        }
        for (date, items) in &self.past {
            archive(doc, date, now)?["todos"] = Value::Array(items.clone());
        }
        doc.insert("date".into(), self.today.clone().into());
        doc.insert("todos".into(), Value::Array(self.live.clone()));
        doc.insert("scheduled".into(), Value::Array(self.scheduled.clone()));
        let active = self.live.iter().filter(|item| item["completed"] == false && item["startedAt"].is_number())
            .max_by_key(|item| item["startedAt"].as_i64()).map(|item| item["id"].clone());
        doc.insert("activeTodoId".into(), active.unwrap_or_default());
        Ok(())
    }
}

fn is_legacy_daily_seed(note: &Value, daily: &BTreeMap<String, String>) -> bool {
    let Some(id) = note["id"].as_str() else { return false };
    let Some(date) = id.strip_prefix("legacy-daily-").or_else(|| id.strip_prefix("legacy-archive-")) else {
        return false;
    };
    if note["dailyDate"].as_str() != Some(date) {
        return false;
    }
    if note["pinned"] == true || note["title"].as_str().is_some_and(|title| !title.trim().is_empty()) {
        return false;
    }
    daily.get(date).map(String::as_str) == note["content"].as_str()
}

impl Notes {
    pub(super) fn read(db: &Connection) -> io::Result<Self> {
        let mut daily = rows(db, "SELECT date,content FROM days")?;
        let mut entries = Vec::new();
        for (id, text) in rows(db, "SELECT id,body FROM notes")?.into_iter().rev() {
            let note: Value = serde_json::from_str(&text)?;
            if id.is_empty() || note["id"] != id || !note["content"].is_string()
                || !note["createdAt"].is_number() || !note["modifiedAt"].is_number()
            {
                return Err(damaged());
            }
            if let Some(date) = note["dailyDate"].as_str() {
                if !day(date) {
                    return Err(damaged());
                }
                daily.insert(date.into(), note["content"].as_str().ok_or_else(damaged)?.into());
            }
            entries.push(note);
        }
        let gone = rows(db, "SELECT id,CAST(at AS TEXT) FROM gone")?.into_iter()
            .map(|(id, at)| Ok((id, at.parse::<u64>().map_err(|_| damaged())?)))
            .collect::<io::Result<_>>()?;
        Ok(Self { entries, daily, gone })
    }

    pub(super) fn count(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn apply(&self, doc: &mut Document, now: u64, advance_date: bool) -> io::Result<()> {
        prepare(doc)?;
        if advance_date
            && let Some(latest) = self.daily.keys().next_back()
            && day(latest)
            && doc["date"].as_str().is_some_and(|current| current.is_empty() || current < latest.as_str())
        {
            doc.insert("date".into(), latest.clone().into());
        }
        let exported: Vec<Value> = self
            .entries
            .iter()
            .filter(|note| !is_legacy_daily_seed(note, &self.daily))
            .cloned()
            .collect();
        doc.insert("dailyNote".into(), "".into());
        for item in doc.get_mut("archives").and_then(Value::as_array_mut).ok_or_else(damaged)? {
            if !item["date"].as_str().is_some_and(day) {
                return Err(damaged());
            }
            item["dailyNote"] = "".into();
        }
        for (date, content) in &self.daily {
            if doc["date"] == date.as_str() {
                doc.insert("dailyNote".into(), content.clone().into());
            } else {
                archive(doc, date, now)?["dailyNote"] = content.clone().into();
            }
        }
        let stones = doc.entry("tombstones").or_insert_with(|| json!([])).as_array_mut().ok_or_else(damaged)?;
        stones.retain(|stone| !self.gone.contains_key(stone["id"].as_str().unwrap_or_default())
            && !exported.iter().any(|note| note["id"] == stone["id"]));
        stones.extend(self.gone.iter().map(|(id, at)| tombstone(id, *at)));
        doc.insert("notes".into(), Value::Array(exported));
        Ok(())
    }
}
