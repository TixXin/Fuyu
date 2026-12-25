use std::sync::Arc;

use serde_json::Value;

use super::{Ask, Outcome, Query, address, json, trouble};
use crate::format::krc;
use crate::found::Found;
use crate::simple::{Names, Simple};
use crate::uses::Net;

const WHO: &str = "Kugou";
const SONG_SEARCH: &str = "http://mobilecdn.kugou.com/api/v3/search/song";
const LYRICS_SEARCH: &str = "https://lyrics.kugou.com/search";
const LYRICS_DOWNLOAD: &str = "https://lyrics.kugou.com/download";

pub fn check(search: &Value) -> Outcome<()> {
    let code = search["errcode"].as_i64().unwrap_or(0);
    if search["status"].as_i64() == Some(0) || code != 0 { trouble(format!("{WHO} refused the search ({code})")) } else { Ok(()) }
}

pub fn ranked_songs(search: &Value, query: &Query, names: &Names, by_title: bool) -> Vec<(String, i64)> {
    let songs = search["data"]["info"].as_array().into_iter().flatten();
    let songs = songs.filter_map(|song| {
        let length = song["duration"].as_i64().unwrap_or(0).saturating_mul(1000);
        let singer = song["singername"].as_str().unwrap_or_default().to_owned();
        Some((song["songname"].as_str()?, singer, length, (song["hash"].as_str()?.to_owned(), length)))
    });
    query.ranked(songs, names, by_title)
}

async fn ask(net: &Arc<dyn Net>, base: &str, query: &[(&str, &str)]) -> Outcome<Value> {
    match json(net, Ask::new(WHO, address(base, query))).await? {
        Some(answer) => Ok(answer),
        None => trouble(format!("{WHO} answered 404")),
    }
}

async fn search(net: &Arc<dyn Net>, simple: &Simple, keyword: &str, query: &Query, by_title: bool) -> Outcome<Vec<(String, i64)>> {
    let answer = ask(net, SONG_SEARCH, &[("format", "json"), ("keyword", keyword), ("page", "1"), ("pagesize", "20")]).await?;
    check(&answer)?;
    Ok(simple.settled(|names| ranked_songs(&answer, query, names, by_title)).await)
}

async fn download(net: &Arc<dyn Net>, simple: &Simple, hash: &str, length: i64, title: &str) -> Outcome<Option<Found>> {
    let length = length.to_string();
    let answer = ask(net, LYRICS_SEARCH, &[("ver", "1"), ("man", "yes"), ("client", "pc"), ("hash", hash), ("duration", &length)]).await?;
    let first = &answer["candidates"][0];
    let (Some(id), Some(key)) = (first["id"].as_str(), first["accesskey"].as_str()) else { return Ok(None) };
    let asked = [("ver", "1"), ("client", "pc"), ("id", id), ("accesskey", key), ("fmt", "krc"), ("charset", "utf8")];
    let answer = ask(net, LYRICS_DOWNLOAD, &asked).await?;
    let Some(text) = answer["content"].as_str().and_then(krc::decrypt_base64) else { return Ok(None) };
    simple.rest(text.len()).await;
    Ok(krc::read(&text, title))
}

pub async fn fetch(net: &Arc<dyn Net>, simple: &Simple, query: &Query, by_title: bool) -> Outcome<Option<Found>> {
    let mut songs = search(net, simple, &query.keyword(by_title), query, by_title).await?;
    if let (true, false, Some(wider)) = (songs.is_empty(), by_title, query.wider_keyword()) {
        songs = search(net, simple, &wider, query, false).await?;
    }
    let mut outcome = Ok(None);
    for (hash, length) in songs {
        match download(net, simple, &hash, length, &query.title).await {
            Ok(Some(found)) => return Ok(Some(found)),
            Ok(None) => {}
            failed => outcome = failed,
        }
    }
    outcome
}
