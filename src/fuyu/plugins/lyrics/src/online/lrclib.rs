use std::sync::Arc;

use fuyu_system_net::net::Net;
use serde::Deserialize;
use serde_json::Value;

use super::{Ask, OWN_NAME, Outcome, Query, Trouble, address, json};
use crate::format::lrc;
use crate::found::Found;
use crate::matching::{base_title, clean_title, is_traditional, named_in_simplified};
use crate::simple::{Names, Simple};

const WHO: &str = "LRCLIB";
const GET: &str = "https://lrclib.net/api/get";
const SEARCH: &str = "https://lrclib.net/api/search";

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Record {
    pub track_name: String,
    pub artist_name: String,
    pub duration: f64,
    pub synced_lyrics: Option<String>,
}

impl Record {
    fn words(&self) -> Option<&str> {
        self.synced_lyrics.as_deref().filter(|lyrics| !lyrics.trim().is_empty())
    }
}

pub fn best_match<'a>(records: &'a [Record], query: &Query, names: &Names, by_title: bool) -> Option<&'a str> {
    let simplified = named_in_simplified(&query.title, &query.artist);
    let ranked = records.iter().filter_map(|record| {
        let words = record.words()?;
        let length = (record.duration * 1000.0) as i64;
        let rank = names.rank(query.playing(), (&record.track_name, &record.artist_name, length), by_title)?;
        Some(((rank.0, simplified && is_traditional(words), rank.1, rank.2), words))
    });
    ranked.min_by_key(|(rank, _)| *rank).map(|(_, words)| words)
}

async fn ask(net: &Arc<dyn Net>, base: &str, query: &[(&str, &str)]) -> Outcome<Option<Value>> {
    json(net, Ask::new(WHO, address(base, query)).named(OWN_NAME)).await
}

async fn search(net: &Arc<dyn Net>, simple: &Simple, query: &Query, title: &str, by_title: bool) -> Outcome<Option<String>> {
    let mut words = vec![("track_name", title)];
    if !by_title && !query.artist.is_empty() {
        words.push(("artist_name", &query.artist));
    }
    let Some(answer) = ask(net, SEARCH, &words).await? else { return Ok(None) };
    let records: Vec<Record> = serde_json::from_value(answer).map_err(|_| Trouble(format!("{WHO} sent something unexpected")))?;
    Ok(simple.settled(|names| best_match(&records, query, names, by_title).map(str::to_owned)).await)
}

async fn exact(net: &Arc<dyn Net>, query: &Query) -> Outcome<Option<String>> {
    if query.duration_ms <= 0 || query.artist.is_empty() {
        return Ok(None);
    }
    let seconds = ((query.duration_ms + 500) / 1000).to_string();
    let words =
        [("track_name", query.title.as_str()), ("artist_name", &query.artist), ("album_name", &query.album), ("duration", &seconds)];
    let Some(answer) = ask(net, GET, &words).await? else { return Ok(None) };
    let record: Record = serde_json::from_value(answer).map_err(|_| Trouble(format!("{WHO} sent something unexpected")))?;
    Ok(record.words().map(str::to_owned))
}

pub async fn fetch(net: &Arc<dyn Net>, simple: &Simple, query: &Query, by_title: bool) -> Outcome<Option<Found>> {
    let exact = if by_title { None } else { exact(net, query).await? };
    let settled = |words: &String| !is_traditional(words) || !named_in_simplified(&query.title, &query.artist);
    if let Some(words) = exact.as_ref().filter(|words| settled(words)) {
        return Ok(lrc::read(words, ""));
    }
    let title = if by_title { base_title(&query.title) } else { clean_title(&query.title) };
    let mut found = search(net, simple, query, &title, by_title).await?;
    if let (None, false, Some(wider)) = (&found, by_title, query.wider_title()) {
        found = search(net, simple, query, &wider, false).await?;
    }
    let words = match (found, exact) {
        (Some(found), Some(exact)) if is_traditional(&found) => Some(exact),
        (found, exact) => found.or(exact),
    };
    Ok(words.and_then(|words| lrc::read(&words, "")))
}
