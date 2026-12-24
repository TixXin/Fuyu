use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::address::{label, normalize};
use crate::phrase::{clock, cut, date};

const MAX_TITLE_CHARS: usize = 200;
const APP: &str = "fuyu-links";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Link {
    pub id: String,
    pub url: String,
    pub title: String,
    pub added_at: i64,
    pub changed_at: i64,
}

impl Link {
    pub fn shown(&self) -> String {
        if self.title.is_empty() { label(&self.url) } else { self.title.clone() }
    }
}

pub fn clean_title(title: &str) -> String {
    cut(&title.split_whitespace().collect::<Vec<_>>().join(" "), MAX_TITLE_CHARS)
}

pub fn export(links: &[Link], at_ms: i64) -> String {
    let file = json!({ "app": APP, "version": 1, "exportedAt": at_ms, "links": links });
    serde_json::to_string_pretty(&file).unwrap_or_default()
}

pub fn file_name(local_ms: i64, number: u32) -> String {
    let (year, month, day) = date(local_ms);
    let (hour, minute) = clock(local_ms);
    let number = if number > 1 { format!(" ({number})") } else { String::new() };
    format!("{APP}-{year:04}-{month:02}-{day:02}-{hour:02}{minute:02}{number}.json")
}

fn entry(value: &Value) -> Option<(String, String)> {
    match value {
        Value::String(url) => Some((url.clone(), String::new())),
        Value::Object(fields) => {
            let title = match fields.get("title") {
                None => "",
                Some(title) => title.as_str()?,
            };
            Some((fields.get("url")?.as_str()?.to_owned(), title.to_owned()))
        }
        _ => None,
    }
}

fn listed(value: &Value) -> Option<Vec<(String, String)>> {
    value.as_array()?.iter().map(entry).collect()
}

pub fn parse(content: &str) -> Vec<(String, String)> {
    let content = content.trim_start_matches('\u{feff}');
    let json = serde_json::from_str::<Value>(content).ok();
    let entries = json.as_ref().and_then(|json| listed(json.get("links").unwrap_or(json)));
    entries.unwrap_or_else(|| {
        content
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("http://") || line.starts_with("https://"))
            .map(|line| (line.to_owned(), String::new()))
            .collect()
    })
}

pub fn accepted(url: &str, title: &str) -> Option<(String, String)> {
    Some((normalize(url)?, clean_title(title)))
}
