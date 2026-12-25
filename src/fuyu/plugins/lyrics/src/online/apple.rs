use std::sync::{Arc, Mutex, PoisonError};

use fuyu_system_net::net::SecretHeader;
use serde_json::Value;

use super::{Ask, Outcome, Query, encoded, send, trouble};
use crate::format::ttml;
use crate::found::Found;
use crate::simple::{Names, Simple};
use crate::uses::Net;

pub const TOKEN: &str = "apple-music-token";

const WHO: &str = "Apple Music";
const HOST: &str = "amp-api.music.apple.com";
const BROWSE: &str = "https://music.apple.com/us/browse";
const API: &str = "https://amp-api.music.apple.com/v1";
const DEFAULT_STOREFRONT: &str = "cn";
const DEFAULT_LANGUAGE: &str = "zh-Hans-CN";
const PLAYERS: [&str; 2] = ["applemusic", "apple.music"];
const REFUSED: u16 = 401;

#[derive(Clone, Default)]
pub struct Developer(Arc<Mutex<Option<String>>>);

impl Developer {
    fn kept(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn keep(&self, token: Option<String>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = token;
    }
}

pub fn plays(app: &str) -> bool {
    let app = app.to_lowercase();
    PLAYERS.iter().any(|needle| app.contains(needle))
}

pub fn script_url(html: &str) -> Option<String> {
    let starts = html.match_indices("assets/index").map(|(at, _)| at);
    starts.into_iter().find_map(|start| {
        let (path, _) = html[start..].split_once(".js")?;
        (!path.contains(['"', '\'', ' ', '<'])).then(|| format!("https://music.apple.com/{path}.js"))
    })
}

pub fn developer_token(script: &str) -> Option<String> {
    let outside = |c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    let candidates = script.match_indices("eyJ").map(|(at, _)| script[at..].split(outside).next().unwrap_or_default());
    candidates
        .into_iter()
        .find(|candidate| candidate.split('.').count() == 3 && candidate.split('.').all(|part| !part.is_empty()))
        .map(str::to_owned)
}

fn place_of(answer: Option<&Value>) -> (String, String) {
    let place = answer.map(|answer| &answer["data"][0]["attributes"]);
    let read = |name: &str| place.and_then(|place| place[name].as_str());
    match read("storefront") {
        Some(id) => (id.to_owned(), read("defaultLanguageTag").unwrap_or(DEFAULT_LANGUAGE).to_owned()),
        None => (DEFAULT_STOREFRONT.to_owned(), DEFAULT_LANGUAGE.to_owned()),
    }
}

pub fn search_url(storefront: &str, language: &str, term: &str) -> String {
    format!("{API}/catalog/{storefront}/search?term={}&types=songs&limit=20&l={}", encoded(term), encoded(language))
}

pub fn lyrics_urls(storefront: &str, language: &str, id: &str) -> [String; 3] {
    let song = format!("{API}/catalog/{storefront}/songs/{id}");
    let language = encoded(language);
    [
        format!("{song}/syllable-lyrics?l={language}&extend=ttmlLocalizations"),
        format!("{song}?include[songs]=lyrics,syllable-lyrics&l={language}"),
        format!("{song}/lyrics?l={language}"),
    ]
}

pub fn best_song(answer: &Value, query: &Query, names: &Names) -> Option<String> {
    let songs = answer["results"]["songs"]["data"].as_array()?.iter();
    let mut songs: Vec<(&str, i64, bool)> = songs
        .filter_map(|song| {
            let about = &song["attributes"];
            let length = about["durationInMillis"].as_i64().unwrap_or(0);
            let named = (about["name"].as_str()?, about["artistName"].as_str()?, length);
            let id = song["id"].as_str().filter(|id| id.bytes().all(|byte| byte.is_ascii_alphanumeric()))?;
            names.is_same(query.playing(), named).then(|| (id, length, about["hasLyrics"].as_bool().unwrap_or(true)))
        })
        .collect();
    if songs.iter().any(|(_, _, has_words)| *has_words) {
        songs.retain(|(_, _, has_words)| *has_words);
    }
    let far = |length: i64| if query.duration_ms > 0 { (query.duration_ms - length).abs() } else { 0 };
    songs.into_iter().min_by_key(|(_, length, _)| far(*length)).map(|(id, _, _)| id.to_owned())
}

fn ttml_in(about: &Value) -> Option<&str> {
    let filled = |value: &'_ Value| value.as_str().is_some_and(|text| !text.is_empty());
    let places = &about["ttmlLocalizations"];
    let inner = places.as_object().into_iter().flat_map(|places| places.values().map(|value| &value["ttml"]));
    [&about["ttml"], places].into_iter().chain(inner).find(|value| filled(value)).and_then(Value::as_str)
}

pub fn words_of(answer: &Value) -> Option<Found> {
    let song = &answer["data"][0];
    let related = ["syllable-lyrics", "lyrics"].iter().map(|name| &song["relationships"][name]["data"][0]["attributes"]);
    ttml::read([&song["attributes"]].into_iter().chain(related).find_map(ttml_in)?)
}

struct Visit<'a> {
    net: &'a Arc<dyn Net>,
    developer: String,
}

impl Visit<'_> {
    async fn ask(&self, url: String, as_user: bool) -> Outcome<(u16, Option<Value>)> {
        let mut ask = Ask::new(WHO, url)
            .header("Origin", "https://music.apple.com")
            .header("Accept", "application/json")
            .header("Authorization", &format!("Bearer {}", self.developer));
        if as_user {
            let secret = |name: &str, prefix: &str| SecretHeader {
                name: name.into(),
                secret: TOKEN.into(),
                host: HOST.into(),
                prefix: prefix.into(),
            };
            ask.secret_headers = vec![secret("media-user-token", ""), secret("Cookie", "media-user-token=")];
        }
        let reply = send(self.net, ask).await?;
        Ok((reply.status, serde_json::from_str(&reply.body).ok()))
    }

    async fn answer(&self, url: String, as_user: bool) -> Outcome<Option<Value>> {
        match self.ask(url, as_user).await? {
            (404, _) => Ok(None),
            (200..=299, Some(answer)) => Ok(Some(answer)),
            (200..=299, None) => trouble(format!("{WHO} sent something unexpected")),
            (status, _) => trouble(format!("{WHO} answered {status}")),
        }
    }
}

async fn page(net: &Arc<dyn Net>, url: String) -> Outcome<String> {
    let reply = send(net, Ask::new(WHO, url)).await?;
    if reply.status / 100 == 2 { Ok(reply.body) } else { trouble(format!("{WHO} answered {}", reply.status)) }
}

async fn arrive<'a>(net: &'a Arc<dyn Net>, kept: &Developer) -> Outcome<Visit<'a>> {
    if let Some(developer) = kept.kept() {
        return Ok(Visit { net, developer });
    }
    let Some(script) = script_url(&page(net, BROWSE.to_owned()).await?) else {
        return trouble(format!("{WHO}: the page has no script"));
    };
    let Some(developer) = developer_token(&page(net, script).await?) else {
        return trouble(format!("{WHO}: the script has no token"));
    };
    kept.keep(Some(developer.clone()));
    Ok(Visit { net, developer })
}

pub async fn fetch(net: &Arc<dyn Net>, simple: &Simple, query: &Query, kept: &Developer) -> Outcome<Option<Found>> {
    let visit = arrive(net, kept).await?;
    let place = match visit.ask(format!("{API}/me/storefront"), true).await {
        Ok((REFUSED, _)) => {
            kept.keep(None);
            None
        }
        Ok((200..=299, answer)) => answer,
        _ => None,
    };
    let (storefront, language) = place_of(place.as_ref());
    if !storefront.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return trouble(format!("{WHO} sent something unexpected"));
    }
    let term = query.keyword(false);
    let Some(songs) = visit.answer(search_url(&storefront, &language, &term), false).await? else { return Ok(None) };
    let Some(id) = simple.settled(|names| best_song(&songs, query, names)).await else { return Ok(None) };
    let (mut reached, mut failure) = (false, None);
    for url in lyrics_urls(&storefront, &language, &id) {
        match visit.answer(url, true).await {
            Ok(answer) => {
                reached = true;
                if let Some(found) = answer.as_ref().and_then(words_of) {
                    return Ok(Some(found));
                }
            }
            Err(error) => failure = Some(error),
        }
    }
    match failure {
        Some(error) if !reached => Err(error),
        _ => Ok(None),
    }
}
