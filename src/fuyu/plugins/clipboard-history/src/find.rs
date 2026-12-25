use fuyu_contracts_clipboard::{Kind, Only};

use crate::item::Item;
use crate::spell::sounds_like;

const MAX_SHAPED: usize = 20_000;
const MAX_COLOR: usize = 100;
const DAY_MS: i64 = 86_400_000;
const FILE_ENDINGS: &[&str] = &[
    "txt", "md", "png", "jpg", "jpeg", "gif", "webp", "pdf", "zip", "rs", "ts", "tsx", "js", "json", "toml", "yml",
    "yaml", "exe", "dll", "doc", "docx", "xls", "xlsx", "html", "css", "py", "go", "java", "log", "csv",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Link,
    Color,
    Json,
}

pub fn shape(text: &str) -> Option<Shape> {
    let text = text.trim();
    if text.is_empty() || text.len() > MAX_SHAPED {
        return None;
    }
    if is_link(text) {
        return Some(Shape::Link);
    }
    if is_color(text) {
        return Some(Shape::Color);
    }
    let wrapped = (text.starts_with('{') && text.ends_with('}')) || (text.starts_with('[') && text.ends_with(']'));
    (wrapped && serde_json::from_str::<serde::de::IgnoredAny>(text).is_ok()).then_some(Shape::Json)
}

fn is_link(text: &str) -> bool {
    if text.chars().any(char::is_whitespace) {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    let address = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"));
    let host = address.unwrap_or(&lower).split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.split(':').next().unwrap_or_default();
    if address.is_some() {
        return host == "localhost" || host.contains('.');
    }
    let labelled = host.split('.').all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    host.rsplit_once('.').is_some_and(|(_, ending)| {
        labelled && ending.len() >= 2 && ending.bytes().all(|b| b.is_ascii_alphabetic()) && !FILE_ENDINGS.contains(&ending)
    })
}

fn is_color(text: &str) -> bool {
    if text.len() > MAX_COLOR {
        return false;
    }
    if let Some(digits) = text.strip_prefix('#') {
        return [3, 4, 6, 8].contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_hexdigit());
    }
    let lower = text.to_ascii_lowercase();
    let inside = ["rgb(", "rgba(", "hsl(", "hsla("]
        .iter()
        .find_map(|head| lower.strip_prefix(head))
        .and_then(|rest| rest.strip_suffix(')'));
    inside.is_some_and(|inside| !inside.is_empty() && inside.chars().all(|c| c.is_ascii_digit() || " ,.%/-deg".contains(c)))
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Query {
    words: Vec<String>,
    tags: Vec<String>,
    days: Option<(i64, i64)>,
    only: Vec<Only>,
    json: bool,
    plain: bool,
    app: Option<String>,
}

const RULES: &[&str] = &[
    "today", "yesterday", "week", "img", "image", "images", "file", "files", "link", "links", "color", "colors", "json",
    "text", "fav", "favorite", "favorites", "app:",
];

impl Query {
    pub fn read(typed: &str) -> Self {
        let mut query = Self::default();
        for word in typed.split_whitespace() {
            let lower = word.to_lowercase();
            if let Some(tag) = lower.strip_prefix(['#', '＃']).filter(|tag| !tag.is_empty()) {
                query.tags.push(tag.to_owned());
            } else if let Some(rule) = lower.strip_prefix('/') {
                query.rule(rule, &lower);
            } else {
                query.words.push(lower);
            }
        }
        query
    }

    fn rule(&mut self, rule: &str, word: &str) {
        if let Some(name) = rule.strip_prefix("app:") {
            self.app = Some(name.to_owned()).filter(|name| !name.is_empty());
            return;
        }
        match rule {
            "today" => self.days = Some((0, 0)),
            "yesterday" => self.days = Some((1, 1)),
            "week" => self.days = Some((0, 6)),
            "img" | "image" | "images" => self.only.push(Only::Images),
            "file" | "files" => self.only.push(Only::Files),
            "link" | "links" => self.only.push(Only::Links),
            "color" | "colors" => self.only.push(Only::Colors),
            "fav" | "favorite" | "favorites" => self.only.push(Only::Favorites),
            "json" => self.json = true,
            "text" => self.plain = true,
            _ if RULES.iter().any(|known| known.starts_with(rule)) => {}
            _ => self.words.push(word.to_owned()),
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn matches(&self, item: &Item, now: i64, offset_ms: i64) -> bool {
        if !self.only.iter().all(|only| is(item, *only)) {
            return false;
        }
        if self.plain && item.kind != Kind::Text {
            return false;
        }
        if self.json && item.text.as_deref().filter(|_| !item.masked).and_then(shape) != Some(Shape::Json) {
            return false;
        }
        if let Some((from, to)) = self.days {
            let back = day(now, offset_ms) - day(item.copied_at, offset_ms);
            if back < from || back > to {
                return false;
            }
        }
        let source = item.source.as_ref().map(|source| source.name.to_lowercase()).unwrap_or_default();
        if self.app.as_ref().is_some_and(|app| !source.contains(app.as_str())) {
            return false;
        }
        if !self.tags.iter().all(|wanted| item.tags.iter().any(|tag| tag.to_lowercase() == *wanted)) {
            return false;
        }
        if self.words.is_empty() {
            return true;
        }
        let text = item.text.as_deref().filter(|_| !item.masked).unwrap_or_default();
        let files = item.files.iter().flatten().map(String::as_str);
        let ocr = item.other.get("ocrText").and_then(serde_json::Value::as_str).filter(|_| !item.masked);
        let all: Vec<&str> = [item.preview.as_str(), text, item.note.as_str(), source.as_str()]
            .into_iter()
            .chain(files)
            .chain(ocr)
            .collect();
        self.words.iter().all(|word| all.iter().any(|field| has(field, word)) || sounds_like(item, word))
    }
}

fn begins(text: &str, word: &str) -> bool {
    let mut letters = text.chars().flat_map(char::to_lowercase);
    word.chars().all(|wanted| letters.next().is_some_and(|letter| letter == wanted || (wanted, letter) == ('ς', 'σ')))
}

pub fn has(text: &str, word: &str) -> bool {
    let Some(first) = word.chars().next() else {
        return true;
    };
    let mut capital = first.to_uppercase();
    let capital = capital.next().filter(|letter| capital.len() == 0 && *letter != first);
    [Some(first), capital]
        .into_iter()
        .flatten()
        .any(|letter| text.match_indices(letter).any(|(at, _)| begins(&text[at..], word)))
}

pub fn day(at_ms: i64, offset_ms: i64) -> i64 {
    (at_ms + offset_ms).div_euclid(DAY_MS)
}

pub fn is(item: &Item, only: Only) -> bool {
    let text = || item.text.as_deref().filter(|text| !item.masked && text.len() <= MAX_SHAPED).unwrap_or_default().trim();
    match only {
        Only::All => true,
        Only::Favorites => item.favorite,
        Only::Images => item.kind == Kind::Image,
        Only::Files => item.kind == Kind::Files,
        Only::Links => is_link(text()),
        Only::Colors => !is_link(text()) && is_color(text()),
    }
}

pub fn select<'a>(items: &'a [Item], only: Only, query: &Query, now: i64, offset_ms: i64) -> Vec<&'a Item> {
    items.iter().filter(|item| is(item, only) && query.matches(item, now, offset_ms)).collect()
}
