use serde_json::{json, Value};

use super::found::{browser_client, from_lines, lrc_lines, FoundLyrics};
use super::matching::{base_title, title_key, track_rank};
use super::qrc;

const SMARTBOX: &str = "https://c.y.qq.com/splcloud/fcgi-bin/smartbox_new.fcg";
const MUSICU: &str = "https://u.y.qq.com/cgi-bin/musicu.fcg";
const REFERER: &str = "https://y.qq.com/";
const MAX_CANDIDATES: usize = 3;

fn valid_mid(mid: &str) -> bool {
    !mid.is_empty() && mid.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

pub(super) fn ranked_songs(search: &Value, title: &str, artist: &str, duration_ms: i64, allow_title_fallback: bool) -> Vec<String> {
    let mut ranked: Vec<((u8, bool, i64, usize), String)> = Vec::new();
    if let Some(items) = search["data"]["song"]["itemlist"].as_array() {
        for (index, song) in items.iter().enumerate() {
            let Some(name) = song["name"].as_str() else { continue };
            let singer = song["singer"].as_str().unwrap_or_default();
            let Some(mid) = song["mid"].as_str().filter(|mid| valid_mid(mid)) else { continue };
            if let Some(rank) = track_rank((title, artist, duration_ms), (name, singer, 0), allow_title_fallback) {
                ranked.push(((rank.0, rank.1, rank.2, index), mid.to_string()));
            }
        }
    }
    if ranked.is_empty() {
        if let Some(list) = search["data"]["song"]["list"].as_array() {
            for (index, song) in list.iter().enumerate() {
                let Some(name) = song["songname"].as_str() else { continue };
                let Some(singers_raw) = song["singer"].as_array() else { continue };
                let singers: Vec<&str> = singers_raw.iter().filter_map(|singer| singer["name"].as_str()).collect();
                let length = song["interval"].as_i64().unwrap_or(0) * 1000;
                let Some(mid) = song["songmid"].as_str().filter(|mid| valid_mid(mid)) else { continue };
                if let Some(rank) = track_rank((title, artist, duration_ms), (name, &singers.join(", "), length), allow_title_fallback) {
                    ranked.push(((rank.0, rank.1, rank.2, index), mid.to_string()));
                }
            }
        }
    }
    ranked.sort_by_key(|(key, _)| *key);
    let mut mids = Vec::new();
    for (_, mid) in ranked {
        if !mids.contains(&mid) {
            mids.push(mid);
            if mids.len() >= MAX_CANDIDATES {
                break;
            }
        }
    }
    mids
}

#[cfg(test)]
pub(super) fn best_song(search: &Value, title: &str, artist: &str, duration_ms: i64) -> Option<String> {
    ranked_songs(search, title, artist, duration_ms, false).into_iter().next()
}

pub(super) fn check_search(search: &Value) -> Result<(), String> {
    match search["code"].as_i64() {
        Some(0) | None => Ok(()),
        Some(code) => Err(format!("QQ Music search refused ({code})")),
    }
}

fn lyric_request(mid: &str) -> String {
    json!({
        "comm": { "ct": 24, "cv": 0, "format": "json" },
        "req": {
            "module": "music.musichallSong.PlayLyricInfo",
            "method": "GetPlayLyricInfo",
            "param": { "songMid": mid, "crypt": 1, "ct": 19, "cv": 2111, "qrc": 1, "trans": 1, "roma": 0, "lrc_t": 0, "qrc_t": 0, "trans_t": 0, "type": 0 },
        },
    })
    .to_string()
}

fn plain(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        None
    } else if text.starts_with('[') || text.starts_with('<') {
        Some(text.to_string())
    } else {
        qrc::decrypt(text)
    }
}

pub(super) fn lyrics_of(data: &Value, title: &str) -> Option<FoundLyrics> {
    let lyric = plain(data["lyric"].as_str()?)?;
    let words: Vec<(u64, String)> = qrc::lines(&lyric).iter().map(|line| (line.start_ms, line.timed_text())).collect();
    let lines = if words.iter().any(|(_, text)| text.contains('<')) { words } else { lrc_lines(&lyric) };
    let translated = lrc_lines(&data["trans"].as_str().and_then(plain).unwrap_or_default());
    let translations: Vec<String> = lines
        .iter()
        .map(|(ms, _)| translated.iter().find(|(at, _)| at.abs_diff(*ms) < 50).map(|(_, text)| text.clone()).unwrap_or_default())
        .map(|text| if text == "//" { String::new() } else { text })
        .collect();
    let has_translation = translations.iter().any(|line| !line.is_empty());
    from_lines(&lines, has_translation.then_some(translations.as_slice()), title)
}

async fn get_json(client: &reqwest::Client, url: &str, query: &[(&str, String)]) -> Result<Value, String> {
    let url = reqwest::Url::parse_with_params(url, query).map_err(|error| error.to_string())?;
    let response = client.get(url).header("Referer", REFERER).send().await.map_err(|error| format!("Could not reach QQ Music: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("QQ Music answered {}", response.status()));
    }
    response.json().await.map_err(|error| format!("QQ Music sent something unexpected: {error}"))
}

async fn search_mids(
    client: &reqwest::Client,
    keyword: &str,
    title: &str,
    artist: &str,
    duration_ms: i64,
    allow_title_fallback: bool,
) -> Result<Vec<String>, String> {
    let search = get_json(client, SMARTBOX, &[("key", keyword.to_string()), ("format", "json".into())]).await?;
    check_search(&search)?;
    Ok(ranked_songs(&search, title, artist, duration_ms, allow_title_fallback))
}

pub(super) async fn fetch(title: &str, artist: &str, duration_ms: i64, allow_title_fallback: bool) -> Result<Option<FoundLyrics>, String> {
    let client = browser_client()?;
    let keyword = if allow_title_fallback {
        base_title(title)
    } else {
        format!("{title} {artist}").trim().to_string()
    };
    let mut mids = search_mids(&client, &keyword, title, artist, duration_ms, allow_title_fallback).await?;
    if mids.is_empty() && !allow_title_fallback {
        let base = base_title(title);
        if !base.is_empty() && base != title_key(title) {
            let relaxed = format!("{base} {artist}").trim().to_string();
            mids = search_mids(&client, &relaxed, title, artist, duration_ms, false).await?;
        }
    }
    let mut last_error = None;
    for mid in mids {
        match get_json(&client, MUSICU, &[("data", lyric_request(&mid))]).await {
            Ok(answer) => {
                if answer["req"]["code"].as_i64() != Some(0) {
                    last_error = Some(format!("QQ Music refused the lyrics request ({})", answer["req"]["code"]));
                    continue;
                }
                if let Some(found) = lyrics_of(&answer["req"]["data"], title) {
                    return Ok(Some(found));
                }
            }
            Err(error) => last_error = Some(error),
        }
    }
    match last_error {
        Some(error) => Err(error),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_result_must_be_the_playing_song() {
        let search = json!({ "data": { "song": { "list": [
            { "songmid": "live", "songname": "晴天 (Live)", "singer": [{ "name": "周杰伦" }], "interval": 300 },
            { "songmid": "cover", "songname": "晴天", "singer": [{ "name": "翻唱者" }], "interval": 269 },
            { "songmid": "001abc", "songname": "晴天", "singer": [{ "name": "周杰伦" }], "interval": 269 },
            { "songmid": "bad&mid", "songname": "晴天", "singer": [{ "name": "周杰伦" }], "interval": 269 },
        ] } } });
        assert_eq!(best_song(&search, "晴天", "周杰伦", 269_500).as_deref(), Some("001abc"));
        assert_eq!(best_song(&search, "七里香", "周杰伦", 0), None);
        assert_eq!(best_song(&json!({}), "晴天", "周杰伦", 0), None);
    }

    #[test]
    fn qrc_wins_over_plain_lines_and_keeps_the_translation() {
        let data = json!({
            "lyric": "<QrcInfos><Lyric_1 LyricContent=\"[1000,1200]故事的(1000,600)小黄花(1600,600)\n[3000,900]从出生(3000,900)\"/></QrcInfos>",
            "trans": "[00:01.00]The little yellow flower\n[00:03.00]//\n",
        });
        let found = lyrics_of(&data, "晴天").unwrap();
        assert_eq!(found.lrc, "[00:01.00]<00:01.00>故事的<00:01.60>小黄花<00:02.20>\n[00:03.00]<00:03.00>从出生<00:03.90>\n");
        assert_eq!(found.translation.as_deref(), Some("[00:01.00]The little yellow flower\n"));
        let lines_only = lyrics_of(&json!({ "lyric": "[00:01.00]故事的小黄花 从出生那年就飘着\n" }), "晴天").unwrap();
        assert_eq!(lines_only.lrc, "[00:01.00]故事的小黄花 从出生那年就飘着\n");
        assert_eq!(lyrics_of(&json!({ "lyric": "not hex" }), "晴天"), None);
        assert_eq!(lyrics_of(&json!({ "lyric": "" }), "晴天"), None);
    }

    #[test]
    fn smartbox_items_rank_exact_artist_first_and_reject_error_codes() {
        let smartbox = json!({ "code": 0, "data": { "song": { "itemlist": [
            { "mid": "003dj", "name": "半生半醉半愚昧", "singer": "DJ鬼鬼于航" },
            { "mid": "003child", "name": "半生半醉半愚昧 (童声版)", "singer": "江小六" },
            { "mid": "003plain", "name": "半生半醉半愚昧", "singer": "张小健" },
        ] } } });
        assert!(check_search(&smartbox).is_ok());
        assert!(check_search(&json!({ "code": 2001 })).is_err());
        assert!(ranked_songs(&smartbox, "半生半醉半愚昧", "泽桐", 184_000, false).is_empty());
        assert_eq!(ranked_songs(&smartbox, "半生半醉半愚昧", "泽桐", 184_000, true), ["003plain", "003dj"]);
        let same_artist_box = json!({ "code": 0, "data": { "song": { "itemlist": [
            { "mid": "002B0nRE23Fl3a", "name": "听雨的声音", "singer": "李大吨" },
        ] } } });
        assert_eq!(ranked_songs(&same_artist_box, "听雨的声音(司凤版)", "李大吨", 140_000, false), ["002B0nRE23Fl3a"]);
    }
}
