use std::ops::Range;

use fuyu_system_capture::screen::Rect;
use fuyu_system_image::ocr::{Codes, Recognized};

const PAD: i32 = 2;
const LONG: usize = 32;
const MIN_VALUE: usize = 4;
const LABELS: [&str; 11] = ["apikey", "accesskey", "secret", "token", "password", "passwd", "pwd", "密码", "口令", "密钥", "令牌"];

fn count(chars: &[char], from: usize, is: impl Fn(char) -> bool) -> usize {
    chars.get(from..).map_or(0, |rest| rest.iter().take_while(|c| is(**c)).count())
}

fn at(chars: &[char], i: usize) -> char {
    chars.get(i).copied().unwrap_or('\0')
}

fn word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn starts(chars: &[char], i: usize, text: &str) -> bool {
    text.chars().enumerate().all(|(n, c)| at(chars, i + n) == c)
}

fn email(chars: &[char], sign: usize) -> Option<Range<usize>> {
    if chars[sign] != '@' {
        return None;
    }
    let local = |c: char| c.is_ascii_alphanumeric() || "._%+-".contains(c);
    let mut end_of_local = sign;
    if end_of_local > 0 && chars[end_of_local - 1].is_whitespace() {
        end_of_local -= 1;
    }
    let start = end_of_local - chars[..end_of_local].iter().rev().take_while(|c| local(**c)).count();
    if start == end_of_local {
        return None;
    }
    let mut label = sign + 1 + usize::from(at(chars, sign + 1).is_whitespace());
    let mut end = None;
    let mut first = true;
    loop {
        let length = count(chars, label, |c| c.is_ascii_alphanumeric() || c == '-');
        let letters = count(chars, label, |c| c.is_ascii_alphabetic());
        if !first && letters >= 2 {
            end = Some(label + letters);
        }
        if length == 0 || at(chars, label + length) != '.' {
            break;
        }
        label += length + 1;
        first = false;
    }
    end.map(|end| start..end)
}

fn separator(chars: &[char], i: usize) -> usize {
    let c = at(chars, i);
    usize::from(c == '-' || (c != '\0' && c.is_whitespace()))
}

fn digits(chars: &[char], i: usize, many: usize) -> Option<usize> {
    (i..i + many).all(|n| at(chars, n).is_ascii_digit()).then_some(i + many)
}

fn mobile(chars: &[char], start: usize) -> Option<usize> {
    if at(chars, start) != '1' || !('3'..='9').contains(&at(chars, start + 1)) || !at(chars, start + 2).is_ascii_digit() {
        return None;
    }
    let mut i = start + 3;
    for _ in 0..2 {
        i += separator(chars, i);
        i = digits(chars, i, 4)?;
    }
    (!at(chars, i).is_ascii_digit()).then_some(i)
}

fn chinese_phone(chars: &[char], i: usize) -> Option<Range<usize>> {
    if i > 0 && chars[i - 1].is_ascii_digit() {
        return None;
    }
    let plus = usize::from(at(chars, i) == '+');
    let prefixed = starts(chars, i + plus, "86").then(|| i + plus + 2 + separator(chars, i + plus + 2)).and_then(|from| mobile(chars, from));
    prefixed.or_else(|| mobile(chars, i)).map(|end| i..end)
}

fn abroad_phone(chars: &[char], i: usize) -> Option<Range<usize>> {
    if at(chars, i) != '+' || !at(chars, i + 1).is_ascii_digit() {
        return None;
    }
    let (mut n, mut end, mut found, mut gap) = (i + 1, i + 1, 0, false);
    loop {
        let c = at(chars, n);
        if c.is_ascii_digit() {
            found += 1;
            end = n + 1;
            gap = false;
        } else if c == '(' || c == ')' {
            gap = false;
        } else if !gap && separator(chars, n) == 1 {
            gap = true;
        } else {
            break;
        }
        n += 1;
    }
    (9..=19).contains(&found).then_some(i..end)
}

fn ipv4(chars: &[char], i: usize) -> Option<Range<usize>> {
    if i > 0 && (chars[i - 1].is_ascii_digit() || chars[i - 1] == '.') {
        return None;
    }
    let mut n = i;
    for part in 0..4 {
        if part > 0 {
            if at(chars, n) != '.' {
                return None;
            }
            n += 1;
        }
        let length = count(chars, n, |c| c.is_ascii_digit());
        let value: u32 = chars.get(n..n + length)?.iter().try_fold(0u32, |sum, c| Some(sum.checked_mul(10)? + c.to_digit(10)?))?;
        if !(1..=3).contains(&length) || value > 255 {
            return None;
        }
        n += length;
    }
    let next = at(chars, n);
    (!next.is_ascii_digit() && next != '.').then_some(i..n)
}

fn ipv6(chars: &[char], i: usize) -> Option<Range<usize>> {
    let hex = |c: char| c.is_ascii_hexdigit();
    if i > 0 && (hex(chars[i - 1]) || chars[i - 1] == ':') {
        return None;
    }
    let (mut n, mut groups) = (i, 0);
    loop {
        let length = count(chars, n, hex);
        if !(1..=4).contains(&length) {
            return None;
        }
        groups += 1;
        n += length;
        if at(chars, n) != ':' {
            break;
        }
        n += 1;
    }
    (4..=8).contains(&groups).then_some(i..n)
}

fn key(chars: &[char], i: usize) -> Option<Range<usize>> {
    let dashed = |c: char| word(c) || c == '-';
    let tail = |prefix: &str, is: &dyn Fn(char) -> bool, least: usize| {
        if !starts(chars, i, prefix) {
            return None;
        }
        let from = i + prefix.len();
        let length = count(chars, from, is);
        (length >= least).then_some(i..from + length)
    };
    let jwt = || {
        if !starts(chars, i, "eyJ") {
            return None;
        }
        let mut n = i + 3;
        for (part, least) in [10, 10, 6].into_iter().enumerate() {
            if part > 0 {
                if at(chars, n) != '.' {
                    return None;
                }
                n += 1;
            }
            let length = count(chars, n, dashed);
            if length < least {
                return None;
            }
            n += length;
        }
        Some(i..n)
    };
    let any = |list: &[&str], is: &dyn Fn(char) -> bool, least| list.iter().find_map(|prefix| tail(prefix, is, least));
    any(&["sk-"], &dashed, 16)
        .or_else(|| any(&["ghp_", "gho_", "ghu_", "ghs_", "ghr_"], &|c| c.is_ascii_alphanumeric(), 20))
        .or_else(|| any(&["github_pat_"], &word, 20))
        .or_else(|| any(&["AKIA"], &|c| c.is_ascii_uppercase() || c.is_ascii_digit(), 16))
        .or_else(|| any(&["xoxa-", "xoxb-", "xoxp-", "xoxo-", "xoxs-", "xoxr-"], &|c| c.is_ascii_alphanumeric() || c == '-', 10))
        .or_else(|| any(&["AIza"], &dashed, 30))
        .or_else(jwt)
}

fn labelled(chars: &[char], i: usize) -> Option<Range<usize>> {
    let mut n = LABELS.iter().find_map(|label| {
        let mut n = i;
        for (place, wanted) in label.chars().enumerate() {
            if place > 0 && wanted == 'k' && (matches!(at(chars, n), '_' | '-') || at(chars, n).is_whitespace()) {
                n += 1;
            }
            if at(chars, n).to_ascii_lowercase() != wanted {
                return None;
            }
            n += 1;
        }
        Some(n)
    })?;
    n += count(chars, n, char::is_whitespace);
    if !matches!(at(chars, n), ':' | '=' | '：') {
        return None;
    }
    n += 1;
    n += count(chars, n, char::is_whitespace);
    let length = count(chars, n, |c| !c.is_whitespace() && !",;，；".contains(c));
    (length >= MIN_VALUE).then_some(n..n + length)
}

fn long_token(chars: &[char], i: usize) -> Option<Range<usize>> {
    let part = |c: char| word(c) || "-+/=".contains(c);
    if i > 0 && part(chars[i - 1]) {
        return None;
    }
    let length = count(chars, i, part);
    let run = chars.get(i..i + length)?;
    let mixed = run.iter().any(char::is_ascii_lowercase) && run.iter().any(char::is_ascii_uppercase) && run.iter().any(char::is_ascii_digit);
    (length >= LONG && mixed).then_some(i..i + length)
}

pub fn sensitive(chars: &[char]) -> Vec<Range<usize>> {
    let matchers = [email, chinese_phone, abroad_phone, ipv4, ipv6, key, labelled, long_token];
    let mut found: Vec<Range<usize>> = (0..chars.len()).flat_map(|i| matchers.iter().filter_map(move |matcher| matcher(chars, i))).collect();
    found.sort_by_key(|range| range.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in found {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}' | '\u{ff00}'..='\u{ffef}')
}

fn padded(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
    let (x, y) = ((left - PAD).max(0), (top - PAD).max(0));
    Rect { x, y, width: right.saturating_add(PAD) - x, height: bottom.saturating_add(PAD) - y }
}

fn edges(x: i32, y: i32, width: u32, height: u32) -> (i32, i32, i32, i32) {
    let add = |from: i32, size: u32| from.saturating_add(i32::try_from(size).unwrap_or(i32::MAX));
    (x, y, add(x, width), add(y, height))
}

pub fn areas(text: &Recognized, codes: &Codes) -> Vec<Rect> {
    let mut areas = Vec::new();
    for line in text.paragraphs.iter().flat_map(|paragraph| &paragraph.lines) {
        let mut chars: Vec<char> = Vec::new();
        let mut spans = Vec::new();
        for word in &line.words {
            let joined = chars.last().is_some_and(|c| is_cjk(*c)) && word.text.chars().next().is_some_and(is_cjk);
            if !chars.is_empty() && !joined {
                chars.push(' ');
            }
            let start = chars.len();
            chars.extend(word.text.chars());
            spans.push(start..chars.len());
        }
        for range in sensitive(&chars) {
            let hit = line
                .words
                .iter()
                .zip(&spans)
                .filter(|(_, span)| span.start < range.end && span.end > range.start)
                .map(|(word, _)| edges(word.bounds.x, word.bounds.y, word.bounds.width, word.bounds.height))
                .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)));
            areas.extend(hit.map(|(left, top, right, bottom)| padded(left, top, right, bottom)));
        }
    }
    for code in &codes.codes {
        let (left, top, right, bottom) = edges(code.bounds.x, code.bounds.y, code.bounds.width, code.bounds.height);
        areas.push(padded(left, top, right, bottom));
    }
    areas
}
