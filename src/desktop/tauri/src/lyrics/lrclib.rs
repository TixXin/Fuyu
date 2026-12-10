use std::time::Duration;

use serde::Deserialize;

use super::matching::{base_title, clean_title, named_in_simplified, title_key, track_rank, traditional_chars};
use crate::system::updater::reqwest_proxy;

const BASE: &str = "https://lrclib.net/api";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const USER_AGENT: &str = concat!("Fuyu/", env!("CARGO_PKG_VERSION"), " (https://github.com/TixXin/fuyu)");

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Record {
    #[serde(default)]
    track_name: String,
    #[serde(default)]
    artist_name: String,
    #[serde(default)]
    duration: f64,
    synced_lyrics: Option<String>,
}

#[cfg(test)]
pub(super) fn best_match(records: &[Record], title: &str, artist: &str, duration_ms: i64) -> Option<String> {
    best_match_with(records, title, artist, duration_ms, false)
}

pub(super) fn best_match_with(records: &[Record], title: &str, artist: &str, duration_ms: i64, allow_title_fallback: bool) -> Option<String> {
    let simplified = named_in_simplified(title, artist);
    records
        .iter()
        .filter(|record| record.synced_lyrics.as_deref().is_some_and(|lyrics| !lyrics.trim().is_empty()))
        .filter_map(|record| {
            let found_ms = (record.duration * 1000.0) as i64;
            let rank = track_rank((title, artist, duration_ms), (&record.track_name, &record.artist_name, found_ms), allow_title_fallback)?;
            let traditional = simplified && is_traditional(record.synced_lyrics.as_deref().unwrap_or_default());
            Some(((rank.0, traditional, rank.1, rank.2), record))
        })
        .min_by_key(|(key, _)| *key)
        .and_then(|(_, record)| record.synced_lyrics.clone())
}

fn is_traditional(lyrics: &str) -> bool {
    traditional_chars(lyrics) > 2
}

fn client() -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder().timeout(REQUEST_TIMEOUT).user_agent(USER_AGENT);
    if let Some(proxy) = reqwest_proxy().map_err(|error| error.to_string())? {
        builder = builder.proxy(proxy);
    }
    builder.build().map_err(|error| format!("Could not create the HTTP client: {error}"))
}

async fn get_json<T: for<'de> Deserialize<'de>>(client: &reqwest::Client, path: &str, query: &[(&str, String)]) -> Result<Option<T>, String> {
    let url = reqwest::Url::parse_with_params(&format!("{BASE}/{path}"), query).map_err(|error| error.to_string())?;
    let response = client.get(url).send().await.map_err(|error| format!("Could not reach LRCLIB: {error}"))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(format!("LRCLIB answered {}", response.status()));
    }
    response.json().await.map(Some).map_err(|error| format!("LRCLIB sent something unexpected: {error}"))
}

pub(super) async fn fetch(title: &str, artist: &str, album: &str, duration_ms: i64, allow_title_fallback: bool) -> Result<Option<String>, String> {
    let client = client()?;
    let mut exact = None;
    if !allow_title_fallback && duration_ms > 0 && !artist.is_empty() {
        let query = [
            ("track_name", title.to_string()),
            ("artist_name", artist.to_string()),
            ("album_name", album.to_string()),
            ("duration", ((duration_ms + 500) / 1000).to_string()),
        ];
        let record: Option<Record> = get_json(&client, "get", &query).await?;
        exact = record.and_then(|record| record.synced_lyrics).filter(|lyrics| !lyrics.trim().is_empty());
        if exact.as_deref().is_some_and(|lyrics| !named_in_simplified(title, artist) || !is_traditional(lyrics)) {
            return Ok(exact);
        }
    }
    let query_title = if allow_title_fallback { base_title(title) } else { clean_title(title) };
    let mut query = vec![("track_name", query_title)];
    if !allow_title_fallback && !artist.is_empty() {
        query.push(("artist_name", artist.to_string()));
    }
    let records: Vec<Record> = get_json(&client, "search", &query).await?.unwrap_or_default();
    let mut found = best_match_with(&records, title, artist, duration_ms, allow_title_fallback);
    if found.is_none() && !allow_title_fallback {
        let base = base_title(title);
        if !base.is_empty() && base != title_key(title) {
            let mut relaxed = vec![("track_name", base)];
            if !artist.is_empty() {
                relaxed.push(("artist_name", artist.to_string()));
            }
            let records: Vec<Record> = get_json(&client, "search", &relaxed).await?.unwrap_or_default();
            found = best_match_with(&records, title, artist, duration_ms, false);
        }
    }
    Ok(match (found, exact) {
        (Some(found), Some(exact)) if is_traditional(&found) => Some(exact),
        (found, exact) => found.or(exact),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(track: &str, artist: &str, seconds: f64, lyrics: Option<&str>) -> Record {
        Record { track_name: track.into(), artist_name: artist.into(), duration: seconds, synced_lyrics: lyrics.map(Into::into) }
    }

    #[test]
    fn search_results_must_be_the_same_track() {
        let records = [
            record("晴天", "别人", 269.0, Some("[00:01.00]cover")),
            record("晴天 (Live)", "周杰伦", 300.0, Some("[00:01.00]live")),
            record("晴天", "周杰伦", 271.0, Some("[00:01.00]near")),
            record("晴天", "周杰伦", 269.5, Some("[00:01.00]closest")),
            record("晴天", "周杰伦", 269.0, None),
        ];
        assert_eq!(best_match(&records, "晴天", "周杰伦", 269_000).as_deref(), Some("[00:01.00]closest"));
        assert_eq!(best_match(&records, "七里香", "周杰伦", 269_000), None);
        assert_eq!(best_match(&records, "晴天", "周杰伦", 200_000), None);
    }

    #[test]
    fn a_track_named_in_simplified_prefers_simplified_lyrics() {
        let records = [
            record("余香", "张小九", 230.0, Some("[00:31.50]劃一根火柴 將慵倦的夜點亮 吐出一縷煙 飄向")),
            record("余香", "张小九", 232.0, Some("[00:31.50]划一根火柴 将慵倦的夜点亮 吐出一缕烟 飘向")),
        ];
        assert!(best_match(&records, "余香", "张小九", 0).is_some_and(|lyrics| lyrics.contains("划一根")));
        assert!(best_match(&records, "余香", "张小九", 230_000).is_some_and(|lyrics| lyrics.contains("划一根")));
        assert!(best_match(&records[..1], "余香", "张小九", 0).is_some_and(|lyrics| lyrics.contains("劃")));
    }

    #[test]
    fn answers_parse_with_missing_fields() {
        let parsed: Vec<Record> = serde_json::from_str(r#"[{"trackName":"A","syncedLyrics":null},{"id":1}]"#).unwrap();
        assert_eq!(parsed.len(), 2);
        assert!(parsed[0].synced_lyrics.is_none());
    }
}
