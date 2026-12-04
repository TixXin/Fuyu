use serde_json::Value;

use super::found::{browser_client, FoundLyrics};
use super::krc;
use super::matching::{base_title, title_key, track_rank};

const SONG_SEARCH: &str = "http://mobilecdn.kugou.com/api/v3/search/song";
const LYRICS_SEARCH: &str = "https://lyrics.kugou.com/search";
const LYRICS_DOWNLOAD: &str = "https://lyrics.kugou.com/download";
const MAX_CANDIDATES: usize = 3;

pub(super) fn check_search(search: &Value) -> Result<(), String> {
    if search["status"].as_i64() == Some(0) {
        return Err(format!("Kugou search refused ({})", search["errcode"]));
    }
    if let Some(code) = search["errcode"].as_i64().filter(|code| *code != 0) {
        return Err(format!("Kugou search refused ({code})"));
    }
    Ok(())
}

pub(super) fn ranked_songs(search: &Value, title: &str, artist: &str, duration_ms: i64, allow_title_fallback: bool) -> Vec<(String, i64)> {
    let Some(info) = search["data"]["info"].as_array() else {
        return Vec::new();
    };
    let mut ranked: Vec<((u8, bool, i64, usize), (String, i64))> = info
        .iter()
        .enumerate()
        .filter_map(|(index, song)| {
            let length = song["duration"].as_i64().unwrap_or(0) * 1000;
            let name = song["songname"].as_str()?;
            let singer = song["singername"].as_str().unwrap_or_default();
            let hash = song["hash"].as_str()?.to_string();
            let rank = track_rank((title, artist, duration_ms), (name, singer, length), allow_title_fallback)?;
            Some(((rank.0, rank.1, rank.2, index), (hash, length)))
        })
        .collect();
    ranked.sort_by_key(|(key, _)| *key);
    let mut out = Vec::new();
    for (_, item) in ranked {
        if !out.iter().any(|(hash, _)| hash == &item.0) {
            out.push(item);
            if out.len() >= MAX_CANDIDATES {
                break;
            }
        }
    }
    out
}

#[cfg(all(test, windows))]
pub(super) fn best_song(search: &Value, title: &str, artist: &str, duration_ms: i64) -> Option<(String, i64)> {
    ranked_songs(search, title, artist, duration_ms, false).into_iter().next()
}

async fn get_json(client: &reqwest::Client, url: &str, query: &[(&str, String)]) -> Result<Value, String> {
    let url = reqwest::Url::parse_with_params(url, query).map_err(|error| error.to_string())?;
    let response = client.get(url).send().await.map_err(|error| format!("Could not reach Kugou: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("Kugou answered {}", response.status()));
    }
    response.json().await.map_err(|error| format!("Kugou sent something unexpected: {error}"))
}

async fn search_candidates(
    client: &reqwest::Client,
    keyword: &str,
    title: &str,
    artist: &str,
    duration_ms: i64,
    allow_title_fallback: bool,
) -> Result<Vec<(String, i64)>, String> {
    let search = get_json(client, SONG_SEARCH, &[("format", "json".into()), ("keyword", keyword.to_string()), ("page", "1".into()), ("pagesize", "20".into())]).await?;
    check_search(&search)?;
    Ok(ranked_songs(&search, title, artist, duration_ms, allow_title_fallback))
}

async fn download_for(client: &reqwest::Client, hash: String, length: i64, title: &str) -> Result<Option<FoundLyrics>, String> {
    let candidates = get_json(client, LYRICS_SEARCH, &[
        ("ver", "1".into()),
        ("man", "yes".into()),
        ("client", "pc".into()),
        ("hash", hash),
        ("duration", length.to_string()),
    ])
    .await?;
    let Some(candidate) = candidates["candidates"].as_array().and_then(|all| all.first()) else {
        return Ok(None);
    };
    let (Some(id), Some(key)) = (candidate["id"].as_str(), candidate["accesskey"].as_str()) else {
        return Ok(None);
    };
    let download = get_json(client, LYRICS_DOWNLOAD, &[
        ("ver", "1".into()),
        ("client", "pc".into()),
        ("id", id.to_string()),
        ("accesskey", key.to_string()),
        ("fmt", "krc".into()),
        ("charset", "utf8".into()),
    ])
    .await?;
    let Some(text) = download["content"].as_str().and_then(krc::decrypt) else {
        return Ok(None);
    };
    Ok(krc::to_lyrics(&text, title))
}

pub(super) async fn fetch(title: &str, artist: &str, duration_ms: i64, allow_title_fallback: bool) -> Result<Option<FoundLyrics>, String> {
    let client = browser_client()?;
    let keyword = if allow_title_fallback {
        base_title(title)
    } else {
        format!("{title} {artist}").trim().to_string()
    };
    let mut songs = search_candidates(&client, &keyword, title, artist, duration_ms, allow_title_fallback).await?;
    if songs.is_empty() && !allow_title_fallback {
        let base = base_title(title);
        if !base.is_empty() && base != title_key(title) {
            let relaxed = format!("{base} {artist}").trim().to_string();
            songs = search_candidates(&client, &relaxed, title, artist, duration_ms, false).await?;
        }
    }
    let mut last_error = None;
    for (hash, length) in songs {
        match download_for(&client, hash, length, title).await {
            Ok(Some(found)) => return Ok(Some(found)),
            Ok(None) => {}
            Err(error) => last_error = Some(error),
        }
    }
    match last_error {
        Some(error) => Err(error),
        None => Ok(None),
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_search_result_must_be_the_playing_song() {
        let search = json!({ "data": { "info": [
            { "hash": "dj", "songname": "余香 (DJ唐小力版)", "singername": "张小九", "duration": 259 },
            { "hash": "cover", "songname": "余香 (女声版)", "singername": "小匆匆", "duration": 244 },
            { "hash": "near", "songname": "餘香", "singername": "張小九", "duration": 248 },
            { "hash": "right", "songname": "余香", "singername": "张小九", "duration": 246 },
        ] } });
        assert_eq!(best_song(&search, "余香", "张小九", 246_019), Some(("right".to_string(), 246_000)));
        assert_eq!(best_song(&search, "余香", "张小九", 0), Some(("near".to_string(), 248_000)));
        assert_eq!(best_song(&search, "七里香", "张小九", 0), None);
        assert_eq!(best_song(&json!({}), "余香", "张小九", 0), None);
    }
}

#[cfg(test)]
mod ranking_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ranked_songs_handles_bracket_spacing_fallback_and_errors() {
        assert!(check_search(&json!({ "status": 1, "errcode": 0 })).is_ok());
        assert!(check_search(&json!({ "status": 0, "errcode": 1001 })).is_err());
        let search = json!({ "status": 1, "errcode": 0, "data": { "info": [
            { "hash": "dj", "songname": "半生半醉半愚昧", "singername": "DJ鬼鬼于航", "duration": 174 },
            { "hash": "child", "songname": "半生半醉半愚昧 (童声版)", "singername": "江小六", "duration": 176 },
            { "hash": "plain", "songname": "半生半醉半愚昧", "singername": "张小健", "duration": 174 },
        ] } });
        assert!(ranked_songs(&search, "半生半醉半愚昧", "泽桐", 184_000, false).is_empty());
        assert_eq!(
            ranked_songs(&search, "半生半醉半愚昧", "泽桐", 184_000, true),
            [("plain".to_string(), 174_000), ("dj".to_string(), 174_000)]
        );
        let spaced = json!({ "status": 1, "errcode": 0, "data": { "info": [
            { "hash": "h1", "songname": "听雨的声音 (司凤版)", "singername": "李大吨", "duration": 139 },
        ] } });
        assert_eq!(ranked_songs(&spaced, "听雨的声音(司凤版)", "李大吨", 140_000, false), [("h1".to_string(), 139_000)]);
    }
}
