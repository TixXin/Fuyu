const MAX_REASON: usize = 200;
const KEY_START: usize = 6;
const HIDDEN: &str = "***";
const PREFIXES: [&str; 13] =
    ["sk-", "github_pat_", "ghp_", "gho_", "ghu_", "ghs_", "ghr_", "xoxb-", "xoxp-", "xoxa-", "xoxr-", "AIza", "AKIA"];
const NAMES: [&str; 7] = ["key", "token", "secret", "password", "passwd", "pwd", "authorization"];
const ENDINGS: [&str; 8] = ["apikey", "_key", "-key", "_token", "-token", "secret", "password", "credentials"];

pub fn reason(said: &str, secret: Option<&str>) -> String {
    let secret = secret.map(str::trim).filter(|secret| !secret.is_empty());
    let mut text = secret.map_or_else(|| said.to_owned(), |secret| said.replace(secret, HIDDEN));
    let start = secret.filter(|secret| secret.len() > KEY_START * 2).and_then(|secret| secret.get(..KEY_START));
    text = hide(&text, start);
    let words = text.split(|letter: char| letter.is_whitespace() || letter.is_control()).filter(|word| !word.is_empty());
    clip(&words.collect::<Vec<_>>().join(" "))
}

pub fn clip(text: &str) -> String {
    match text.char_indices().nth(MAX_REASON) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

#[derive(PartialEq)]
enum Next {
    Anything,
    Named,
    Value,
}

fn hide(text: &str, key_start: Option<&str>) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut next = Next::Anything;
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let inside = in_word(first);
        let end = rest.find(|letter| in_word(letter) != inside).unwrap_or(rest.len());
        let (part, after) = rest.split_at(end);
        rest = after;
        if inside {
            next = word(part, key_start, next, &mut shown);
        } else {
            shown.push_str(part);
        }
    }
    shown
}

fn in_word(letter: char) -> bool {
    letter.is_ascii_graphic() && !matches!(letter, '"' | '\'' | '`' | '<' | '>' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';')
}

fn word(part: &str, key_start: Option<&str>, next: Next, shown: &mut String) -> Next {
    let lower = part.to_ascii_lowercase();
    if matches!(lower.as_str(), "bearer" | "basic") {
        shown.push_str(part);
        return Next::Value;
    }
    if next == Next::Named && matches!(part, ":" | "=") {
        shown.push_str(part);
        return Next::Value;
    }
    if next == Next::Value && !matches!(lower.as_str(), "null" | "none" | "true" | "false" | "-") {
        shown.push_str(HIDDEN);
        return Next::Anything;
    }
    let marked = part.contains("**") || PREFIXES.iter().any(|prefix| part.contains(prefix));
    if marked || key_start.is_some_and(|start| part.contains(start)) || is_mail(part) {
        shown.push_str(HIDDEN);
        return Next::Anything;
    }
    if part.contains("://") {
        shown.push_str(&address(part));
        return Next::Anything;
    }
    let cut = part.find('?').filter(|&at| part[at..].contains('=')).unwrap_or(part.len());
    let part = &part[..cut];
    match part.split_once(['=', ':']) {
        Some((name, "")) if is_secret_name(name) => {
            shown.push_str(part);
            Next::Value
        }
        Some((name, _)) if is_secret_name(name) => {
            shown.push_str(&part[..=name.len()]);
            shown.push_str(HIDDEN);
            Next::Anything
        }
        _ => {
            shown.push_str(part);
            if is_secret_name(part) { Next::Named } else { Next::Anything }
        }
    }
}

fn is_secret_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    NAMES.contains(&name.as_str()) || ENDINGS.iter().any(|ending| name.ends_with(ending))
}

fn is_mail(part: &str) -> bool {
    !part.contains('/') && part.split_once('@').is_some_and(|(name, host)| !name.is_empty() && host.contains('.'))
}

fn address(part: &str) -> String {
    let part = &part[..part.find(['?', '#']).unwrap_or(part.len())];
    let Some((scheme, rest)) = part.split_once("://") else { return part.to_owned() };
    let host_end = rest.find('/').unwrap_or(rest.len());
    match rest[..host_end].rfind('@') {
        Some(at) => format!("{scheme}://{HIDDEN}{}", &rest[at..]),
        None => part.to_owned(),
    }
}
