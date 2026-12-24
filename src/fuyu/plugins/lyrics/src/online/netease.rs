use std::sync::Arc;

use fuyu_system_net::net::Net;
use serde_json::Value;

use super::{Ask, Outcome, Query, address, amll, json, singers, trouble};
use crate::format::{lrc, yrc};
use crate::found::{Found, translate};
use crate::simple::{Names, Simple};
use crate::wait::both;

const WHO: &str = "NetEase";
const CLOUD_SEARCH: &str = "https://music.163.com/api/cloudsearch/pc";
const WEB_SEARCH: &str = "https://music.163.com/api/search/get/web";
const WORD_LYRIC: &str = "https://music.163.com/api/song/lyric/v1";
const LYRIC: &str = "https://music.163.com/api/song/lyric";
const REFERER: &str = "https://music.163.com/";
const LINE_FIELDS: usize = 4;

pub fn check(answer: &Value) -> Outcome<()> {
    match answer["code"].as_i64() {
        Some(200) | None => Ok(()),
        Some(code) => trouble(format!("{WHO} refused ({code})")),
    }
}

pub fn ranked_songs(search: &Value, query: &Query, names: &Names, by_title: bool) -> Vec<u64> {
    let songs = search["result"]["songs"].as_array().into_iter().flatten();
    let songs = songs.filter_map(|song| {
        let singers = singers(&song["ar"]).or_else(|| singers(&song["artists"]))?;
        let length = song["dt"].as_i64().or_else(|| song["duration"].as_i64()).unwrap_or(0);
        Some((song["name"].as_str()?, singers, length, song["id"].as_u64()?))
    });
    query.ranked(songs, names, by_title)
}

pub fn track_id(track: Option<&str>) -> Option<u64> {
    track?.strip_prefix("NCM-")?.parse().ok()
}

pub fn words_of(answer: &Value, title: &str) -> Option<Found> {
    if answer["pureMusic"].as_bool() == Some(true) {
        return Some(Found::pure_music());
    }
    let text = |name: &str| answer[name]["lyric"].as_str();
    let timed = yrc::lines(text("yrc").unwrap_or_default());
    let (mut lines, translation) = if timed.iter().any(|line| !line.words.is_empty()) {
        (timed, text("ytlrc").filter(|text| !text.trim().is_empty()).or_else(|| text("tlyric")))
    } else {
        (lrc::lines(text("lrc")?), text("tlyric"))
    };
    translate(&mut lines, &lrc::lines(translation.unwrap_or_default()));
    Found::without_credits(lines, title)
}

async fn ask(net: &Arc<dyn Net>, base: &str, query: &[(&str, &str)]) -> Outcome<Value> {
    let Some(answer) = json(net, Ask::new(WHO, address(base, query)).header("Referer", REFERER)).await? else {
        return trouble(format!("{WHO} answered 404"));
    };
    check(&answer)?;
    Ok(answer)
}

async fn search(net: &Arc<dyn Net>, simple: &Simple, keyword: &str, query: &Query, by_title: bool) -> Outcome<Vec<u64>> {
    let words = [("s", keyword), ("type", "1"), ("offset", "0"), ("limit", "20")];
    let answer = match ask(net, CLOUD_SEARCH, &words).await {
        Ok(answer) => answer,
        Err(first) => ask(net, WEB_SEARCH, &words).await.map_err(|_| first)?,
    };
    Ok(simple.settled(|names| ranked_songs(&answer, query, names, by_title)).await)
}

async fn lyric(net: &Arc<dyn Net>, id: u64) -> Outcome<Value> {
    let id = id.to_string();
    let fields = [("id", id.as_str()), ("lv", "-1"), ("kv", "-1"), ("tv", "-1"), ("yv", "-1"), ("ytv", "-1"), ("yrv", "-1")];
    match ask(net, WORD_LYRIC, &fields).await {
        Ok(answer) => Ok(answer),
        Err(_) => ask(net, LYRIC, &fields[..LINE_FIELDS]).await,
    }
}

async fn download(net: &Arc<dyn Net>, id: u64, title: &str) -> Outcome<Option<Found>> {
    let (timed, answer) = both(amll::fetch(net, id), lyric(net, id)).await;
    match timed {
        Some(found) => Ok(Some(found)),
        None => Ok(words_of(&answer?, title)),
    }
}

pub async fn fetch(net: &Arc<dyn Net>, simple: &Simple, query: &Query, by_title: bool) -> Outcome<Option<Found>> {
    if let (false, Some(id)) = (by_title, track_id(query.track.as_deref())) {
        return download(net, id, &query.title).await;
    }
    let mut ids = search(net, simple, &query.keyword(by_title), query, by_title).await?;
    if let (true, false, Some(wider)) = (ids.is_empty(), by_title, query.wider_keyword()) {
        ids = search(net, simple, &wider, query, false).await?;
    }
    let title_alone = by_title || query.artist.is_empty();
    let mut outcome = Ok(None);
    for id in ids {
        match download(net, id, &query.title).await {
            Ok(Some(found)) if !(title_alone && found.is_pure_music()) => return Ok(Some(found)),
            Ok(_) => {}
            failed => outcome = failed,
        }
    }
    outcome
}
