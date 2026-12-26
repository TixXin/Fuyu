use std::sync::Arc;

use serde_json::{Value, json as object};

use super::{Ask, Outcome, Query, address, json, singers, trouble};
use crate::format::{lrc, qrc, qrc_cipher};
use crate::found::{Found, translate};
use crate::simple::{Names, Simple};
use crate::uses::Net;

const WHO: &str = "QQ Music";
const SMARTBOX: &str = "https://c.y.qq.com/splcloud/fcgi-bin/smartbox_new.fcg";
const MUSICU: &str = "https://u.y.qq.com/cgi-bin/musicu.fcg";
const REFERER: &str = "https://y.qq.com/";

fn mid(value: &Value) -> Option<String> {
    let mid = value.as_str()?;
    (!mid.is_empty() && mid.bytes().all(|byte| byte.is_ascii_alphanumeric())).then(|| mid.to_owned())
}

pub fn ranked_songs(search: &Value, query: &Query, names: &Names, by_title: bool) -> Vec<String> {
    let found = &search["data"]["song"];
    let items = found["itemlist"].as_array().into_iter().flatten();
    let items = items.filter_map(|song| {
        let singer = song["singer"].as_str().unwrap_or_default().to_owned();
        Some((song["name"].as_str()?, singer, 0, mid(&song["mid"])?))
    });
    let ranked = query.ranked(items, names, by_title);
    if !ranked.is_empty() {
        return ranked;
    }
    let listed = found["list"].as_array().into_iter().flatten();
    let listed = listed.filter_map(|song| {
        let length = song["interval"].as_i64().unwrap_or(0).saturating_mul(1000);
        Some((song["songname"].as_str()?, singers(&song["singer"])?, length, mid(&song["songmid"])?))
    });
    query.ranked(listed, names, by_title)
}

pub fn check(search: &Value) -> Outcome<()> {
    match search["code"].as_i64() {
        Some(0) | None => Ok(()),
        Some(code) => trouble(format!("{WHO} refused the search ({code})")),
    }
}

fn lyric_request(mid: &str) -> String {
    object!({
        "comm": { "ct": 24, "cv": 0, "format": "json" },
        "req": {
            "module": "music.musichallSong.PlayLyricInfo",
            "method": "GetPlayLyricInfo",
            "param": { "songMid": mid, "crypt": 1, "ct": 19, "cv": 2111, "qrc": 1, "trans": 1, "roma": 0, "lrc_t": 0, "qrc_t": 0, "trans_t": 0, "type": 0 },
        },
    })
    .to_string()
}

fn opened(text: &str) -> Option<String> {
    let text = text.trim();
    match text.chars().next()? {
        '[' | '<' => Some(text.to_owned()),
        _ => qrc_cipher::decrypt(text),
    }
}

pub fn words_of(data: &Value, title: &str) -> Option<Found> {
    let lyric = opened(data["lyric"].as_str()?)?;
    let translation = data["trans"].as_str().and_then(opened).unwrap_or_default();
    read(&lyric, &translation, title)
}

fn read(lyric: &str, translation: &str, title: &str) -> Option<Found> {
    let mut lines = qrc::lines(lyric);
    if lines.iter().all(|line| line.words.is_empty()) {
        lines = lrc::lines(lyric);
    }
    translate(&mut lines, &lrc::lines(translation));
    Found::without_credits(lines, title)
}

async fn ask(net: &Arc<dyn Net>, base: &str, query: &[(&str, &str)]) -> Outcome<Value> {
    match json(net, Ask::new(WHO, address(base, query)).header("Referer", REFERER)).await? {
        Some(answer) => Ok(answer),
        None => trouble(format!("{WHO} answered 404")),
    }
}

async fn search(net: &Arc<dyn Net>, simple: &Simple, keyword: &str, query: &Query, by_title: bool) -> Outcome<Vec<String>> {
    let answer = ask(net, SMARTBOX, &[("key", keyword), ("format", "json")]).await?;
    check(&answer)?;
    Ok(simple.settled(|names| ranked_songs(&answer, query, names, by_title)).await)
}

async fn download(net: &Arc<dyn Net>, simple: &Simple, mid: &str, title: &str) -> Outcome<Option<Found>> {
    let answer = ask(net, MUSICU, &[("data", &lyric_request(mid))]).await?;
    match answer["req"]["code"].as_i64() {
        Some(0) => {
            let data = &answer["req"]["data"];
            let Some(lyric) = data["lyric"].as_str().and_then(opened) else { return Ok(None) };
            simple.rest(lyric.len()).await;
            let translation = data["trans"].as_str().and_then(opened).unwrap_or_default();
            simple.rest(lyric.len() + translation.len()).await;
            Ok(read(&lyric, &translation, title))
        }
        code => trouble(format!("{WHO} refused the lyrics ({})", code.unwrap_or(-1))),
    }
}

pub async fn fetch(net: &Arc<dyn Net>, simple: &Simple, query: &Query, by_title: bool) -> Outcome<Option<Found>> {
    let mut mids = search(net, simple, &query.keyword(by_title), query, by_title).await?;
    if let (true, false, Some(wider)) = (mids.is_empty(), by_title, query.wider_keyword()) {
        mids = search(net, simple, &wider, query, false).await?;
    }
    let mut outcome = Ok(None);
    for mid in mids {
        match download(net, simple, &mid, &query.title).await {
            Ok(Some(found)) => return Ok(Some(found)),
            Ok(None) => {}
            failed => outcome = failed,
        }
    }
    outcome
}
