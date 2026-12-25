pub mod amll;
pub mod apple;
pub mod kugou;
pub mod lrclib;
pub mod netease;
pub mod qq;

use std::fmt;
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::collect;
use fuyu_system_net::net::{Chunk, Request, SecretHeader};
use serde_json::Value;

use crate::matching::{base_title, title_key};
use crate::simple::Names;
use crate::uses::Net;

pub const OWN_NAME: &str = concat!("Fuyu/", env!("CARGO_PKG_VERSION"), " (https://github.com/TixXin/fuyu)");
pub const BROWSER_NAME: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36";

const TIMEOUT_MS: u32 = 8_000;
const MAX_ANSWER: usize = 8 * 1024 * 1024;
const MAX_TRIED: usize = 3;
const NOT_FOUND: u16 = 404;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble(pub String);

impl fmt::Display for Trouble {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}

pub type Outcome<T> = Result<T, Trouble>;

pub fn trouble<T>(why: impl Into<String>) -> Outcome<T> {
    Err(Trouble(why.into()))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: i64,
    pub track: Option<String>,
}

impl Query {
    pub fn playing(&self) -> (&str, &str, i64) {
        (&self.title, &self.artist, self.duration_ms)
    }

    fn keyword(&self, by_title: bool) -> String {
        if by_title { base_title(&self.title) } else { format!("{} {}", self.title, self.artist).trim().to_owned() }
    }

    fn wider_title(&self) -> Option<String> {
        Some(base_title(&self.title)).filter(|base| !base.is_empty() && *base != title_key(&self.title))
    }

    fn wider_keyword(&self) -> Option<String> {
        self.wider_title().map(|base| format!("{base} {}", self.artist).trim().to_owned())
    }

    pub fn ranked<'a, T: PartialEq>(
        &self,
        songs: impl Iterator<Item = (&'a str, String, i64, T)>,
        names: &Names,
        by_title: bool,
    ) -> Vec<T> {
        let mut ranked = Vec::new();
        for (name, singer, length, song) in songs {
            if let Some(rank) = names.rank(self.playing(), (name, &singer, length), by_title) {
                let at = ranked.iter().position(|(other, _)| *other > rank).unwrap_or(ranked.len());
                ranked.insert(at, (rank, song));
            }
        }
        let mut kept: Vec<T> = Vec::new();
        for (_, song) in ranked {
            if kept.len() < MAX_TRIED && !kept.contains(&song) {
                kept.push(song);
            }
        }
        kept
    }
}

pub fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn address(base: &str, query: &[(&str, &str)]) -> String {
    let pairs: Vec<String> = query.iter().map(|(name, value)| format!("{name}={}", encoded(value))).collect();
    format!("{base}?{}", pairs.join("&"))
}

pub struct Ask {
    pub who: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub secret_headers: Vec<SecretHeader>,
    pub timeout_ms: u32,
}

impl Ask {
    pub fn new(who: &'static str, url: String) -> Self {
        Self { who, url, headers: vec![("User-Agent".into(), BROWSER_NAME.into())], secret_headers: Vec::new(), timeout_ms: TIMEOUT_MS }
    }

    pub fn named(mut self, name: &str) -> Self {
        self.headers[0].1 = name.to_owned();
        self
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }
}

pub struct Reply {
    pub status: u16,
    pub body: String,
}

pub async fn send(net: &Arc<dyn Net>, ask: Ask) -> Outcome<Reply> {
    let who = ask.who;
    let request = Request {
        url: ask.url,
        headers: ask.headers,
        secret_headers: ask.secret_headers,
        total_timeout_ms: ask.timeout_ms,
        ..Request::default()
    };
    let (out, parts) = collect::<Chunk>();
    if let Err(failure) = net.request(Caller::default(), request, out).await {
        return trouble(format!("{who} could not be reached: {}", failure.code));
    }
    let mut reply = Reply { status: 0, body: String::new() };
    for chunk in parts.take().map_err(|failure| Trouble(format!("{who}: {}", failure.code)))? {
        match chunk {
            Chunk::Head { status, .. } => reply.status = status,
            Chunk::Text { text } if reply.body.len() + text.len() <= MAX_ANSWER => reply.body.push_str(&text),
            Chunk::Text { .. } => return trouble(format!("{who} sent too much")),
            _ => {}
        }
    }
    Ok(reply)
}

pub async fn json(net: &Arc<dyn Net>, ask: Ask) -> Outcome<Option<Value>> {
    let who = ask.who;
    let reply = send(net, ask).await?;
    match reply.status {
        NOT_FOUND => Ok(None),
        200..=299 => match serde_json::from_str(crate::format::without_mark(&reply.body)) {
            Ok(value) => Ok(Some(value)),
            Err(_) => trouble(format!("{who} sent something unexpected")),
        },
        status => trouble(format!("{who} answered {status}")),
    }
}

pub fn singers(list: &Value) -> Option<String> {
    let names: Vec<&str> = list.as_array()?.iter().filter_map(|artist| artist["name"].as_str()).collect();
    Some(names.join(", "))
}
