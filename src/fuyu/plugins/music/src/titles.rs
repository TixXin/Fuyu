use crate::players::{KNOWN, Known, artist_first, is_apple_music};

const BROWSERS: &[&str] =
    &["Google Chrome", "Microsoft Edge", "Microsoft\u{200b} Edge", "Mozilla Firefox", "Brave", "Opera", "Vivaldi", "Arc", "Safari"];
const PROFILES: &[&str] = &["Personal", "Work", "个人", "工作", "无痕", "InPrivate"];
const SEPARATORS: &[&str] = &[" - ", " – ", " — ", " ｜ ", " | "];
const BETWEEN: &[&str] = &[" - ", " – ", " — "];
const STATES: &[&str] = &["▶ ", "⏸ ", "► ", "[Playing] ", "[Paused] ", "[正在播放] ", "[已暂停] ", "[暂停] ", "正在播放：", "正在播放: "];
const NOTHING: &[&str] = &["暂停", "paused", "未在播放"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parsed {
    pub title: String,
    pub artist: String,
}

fn cut_end<'a>(text: &'a str, tail: &str) -> Option<&'a str> {
    let at = text.len().checked_sub(tail.len())?;
    let end = text.get(at..)?;
    end.eq_ignore_ascii_case(tail).then(|| &text[..at])
}

fn cut_start<'a>(text: &'a str, head: &str) -> Option<&'a str> {
    let start = text.get(..head.len())?;
    start.eq_ignore_ascii_case(head).then(|| &text[head.len()..])
}

fn cut_last<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let left = cut_end(text, name)?;
    SEPARATORS.iter().find_map(|between| cut_end(left, between)).map(str::trim)
}

fn cut_first<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let right = cut_start(text, name)?;
    SEPARATORS.iter().find_map(|between| cut_start(right, between)).map(str::trim)
}

pub fn mentions(title: &str, known: &Known) -> bool {
    known.titles.iter().any(|name| title.eq_ignore_ascii_case(name) || cut_last(title, name).is_some() || cut_first(title, name).is_some())
}

pub fn without_browser(mut title: &str) -> &str {
    while let Some(shorter) = BROWSERS.iter().chain(PROFILES).find_map(|name| cut_last(title, name)) {
        title = shorter;
    }
    title
}

fn without_version<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    SEPARATORS.iter().find_map(|between| {
        let (left, right) = text.rsplit_once(between)?;
        cut_start(cut_start(right.trim(), name)?, " v").map(|_| left.trim())
    })
}

fn without_player<'a>(mut text: &'a str, name: &str) -> &'a str {
    if let Some(at) = text.rfind(" [foobar2000") {
        text = text[..at].trim();
    }
    let names = || std::iter::once(name).filter(|name| !name.is_empty()).chain(KNOWN.iter().flat_map(|known| known.titles).copied());
    if let Some(left) = names().find_map(|name| cut_last(text, name).or_else(|| without_version(text, name))) {
        return left;
    }
    let splits = |rest: &&str| BETWEEN.iter().chain(&[" / "]).any(|between| rest.contains(between));
    names().find_map(|name| cut_first(text, name).filter(splits)).unwrap_or(text)
}

fn without_number(text: &str) -> &str {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let rest = (1..=3).contains(&digits).then(|| text[digits..].strip_prefix(". ")).flatten();
    rest.map(str::trim).filter(|rest| !rest.is_empty()).unwrap_or(text)
}

fn is_bare(text: &str, name: &str) -> bool {
    let is = |other: &&str| other.eq_ignore_ascii_case(text);
    text.is_empty()
        || is(&name)
        || KNOWN.iter().any(|known| known.names.iter().chain(known.titles).chain(known.needles).any(is))
        || cut_start(text, "foobar2000 v").is_some()
        || NOTHING.iter().any(is)
}

pub fn parse(title: &str, id: &str, name: &str) -> Option<Parsed> {
    let mut text = title.trim();
    for state in STATES {
        text = text.strip_prefix(state).map_or(text, str::trim);
    }
    text = without_number(without_player(without_browser(text), name));
    if is_bare(text, name) {
        return None;
    }
    for between in BETWEEN {
        let Some((left, rest)) = text.split_once(between) else { continue };
        let (left, right) = (left.trim(), rest.split(between).next().unwrap_or(rest).trim());
        if left.is_empty() || right.is_empty() || is_bare(right, name) {
            continue;
        }
        let (title, artist) = if artist_first(id) { (right, left) } else { (left, right) };
        return Some(Parsed { title: title.to_owned(), artist: artist.to_owned() });
    }
    Some(Parsed { title: text.to_owned(), artist: String::new() })
}

fn without_album<'a>(artist: &'a str, id: &str) -> &'a str {
    if !is_apple_music(id) {
        return artist;
    }
    let cut = [" — ", " – "].iter().filter_map(|between| artist.find(between)).min();
    cut.map(|at| artist[..at].trim()).filter(|left| !left.is_empty()).unwrap_or(artist)
}

pub fn clean(title: &str, artist: &str, id: &str, name: &str) -> Parsed {
    let (title, artist) = (title.trim(), without_album(artist.trim(), id));
    if title.is_empty() {
        return Parsed { title: String::new(), artist: artist.to_owned() };
    }
    if artist.is_empty() {
        return parse(title, id, name).unwrap_or_else(|| Parsed { title: title.to_owned(), artist: String::new() });
    }
    let short = without_player(without_browser(title), name).trim();
    let title = if short.is_empty() { title } else { short };
    Parsed { title: title.to_owned(), artist: artist.to_owned() }
}
