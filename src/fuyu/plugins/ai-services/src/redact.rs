const MAX_REASON: usize = 200;
const KEY_START: usize = 6;
const HIDDEN: &str = "***";
const PREFIXES: [&str; 20] = [
    "sk-",
    "github_pat_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "xoxr-",
    "AIza",
    "AKIA",
    "gsk_",
    "hf_",
    "pplx-",
    "LTAI",
    "AKLT",
    "AKID",
    "eyJhbGci",
];
const SCHEMES: [&str; 4] = ["token", "apikey", "api-key", "digest"];
const NAMES: [&str; 8] = [
    "key",
    "token",
    "secret",
    "password",
    "passwd",
    "pwd",
    "authorization",
    "cookie",
];
const ENDINGS: [&str; 18] = [
    "apikey",
    "_key",
    "-key",
    "_token",
    "-token",
    "secret",
    "password",
    "credentials",
    "accesskey",
    "secretkey",
    "privatekey",
    "accesstoken",
    "refreshtoken",
    "authtoken",
    "sessiontoken",
    "idtoken",
    "-authorization",
    "-cookie",
];

pub fn reason(said: &str, secret: Option<&str>) -> String {
    let secret = secret.map(str::trim).filter(|secret| !secret.is_empty());
    let mut text = secret.map_or_else(|| said.to_owned(), |secret| without(said, secret));
    let start = secret.filter(|secret| secret.len() > KEY_START * 2).and_then(|secret| secret.get(..KEY_START));
    text = hide(&text, start);
    let words = text.split(|letter: char| letter.is_whitespace() || letter.is_control()).filter(|word| !word.is_empty());
    clip(&words.collect::<Vec<_>>().join(" "))
}

fn without(said: &str, secret: &str) -> String {
    let (lower, secret) = (said.to_ascii_lowercase(), secret.to_ascii_lowercase());
    let mut shown = String::with_capacity(said.len());
    let mut from = 0;
    for (at, found) in lower.match_indices(&secret) {
        shown.push_str(&said[from..at]);
        shown.push_str(HIDDEN);
        from = at + found.len();
    }
    shown.push_str(&said[from..]);
    shown
}

pub fn holds_secret(address: &str) -> bool {
    address.contains(['@', '?', '#']) || hide(address, None) != address
}

fn clip(text: &str) -> String {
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
        if next == Next::Value && matches!(first, '"' | '\'' | '`') {
            let inside = &rest[1..];
            let end = closing(inside, first);
            shown.push(first);
            if end > 0 {
                shown.push_str(HIDDEN);
            }
            rest = &inside[end..];
            if !rest.is_empty() {
                shown.push(first);
                rest = &rest[1..];
            }
            next = Next::Anything;
            continue;
        }
        let inside = in_word(first);
        let quoted = |letter: char| next == Next::Value && matches!(letter, '"' | '\'' | '`');
        let end = rest
            .find(|letter| in_word(letter) != inside || quoted(letter))
            .unwrap_or(rest.len());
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

fn closing(text: &str, quote: char) -> usize {
    let mut escaped = false;
    for (at, letter) in text.char_indices() {
        if letter == quote && !escaped {
            return at;
        }
        escaped = letter == '\\' && !escaped;
    }
    text.len()
}

fn in_word(letter: char) -> bool {
    letter.is_ascii_graphic() && !matches!(letter, '"' | '\'' | '`' | '<' | '>' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';')
}

fn word(part: &str, key_start: Option<&str>, next: Next, shown: &mut String) -> Next {
    let lower = part.to_ascii_lowercase();
    let is_scheme = next == Next::Value && SCHEMES.contains(&lower.as_str());
    if is_scheme || matches!(lower.as_str(), "bearer" | "basic") {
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
    if marked
        || key_start.is_some_and(|start| lower.contains(&start.to_ascii_lowercase()))
        || is_mail(part)
    {
        shown.push_str(HIDDEN);
        return Next::Anything;
    }
    if part.contains("://") {
        shown.push_str(&address(part));
        return Next::Anything;
    }
    let cut = part.find('?').filter(|&at| part[at..].contains('=')).unwrap_or(part.len());
    let mut next = Next::Anything;
    for (index, pair) in part[..cut].split('&').enumerate() {
        if index > 0 {
            shown.push('&');
        }
        next = named(pair, shown);
    }
    next
}

fn named(pair: &str, shown: &mut String) -> Next {
    let mut from = 0;
    for (at, _) in pair.match_indices(['=', ':']) {
        if is_secret_name(&pair[from..at]) {
            shown.push_str(&pair[..=at]);
            if at + 1 == pair.len() {
                return Next::Value;
            }
            shown.push_str(HIDDEN);
            return Next::Anything;
        }
        from = at + 1;
    }
    shown.push_str(pair);
    if is_secret_name(&pair[from..]) {
        Next::Named
    } else {
        Next::Anything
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
