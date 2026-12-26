mod tables;

use std::sync::OnceLock;

use crate::matching::traditional_chars;
use tables::{Table, big5, gbk, western};

const COMMON: &str = include_str!("common.txt");

struct Utf8Fit {
    mostly: bool,
    partly: bool,
    broken: bool,
}

fn looks_like_western_pair(ch: char) -> bool {
    ch.len_utf8() == 2 && matches!(0x80 | (ch as u32 & 0x3f), 0x85 | 0x91..=0x97)
}

fn cut_only_at_line_ends(bytes: &[u8]) -> bool {
    bytes.split(|&byte| byte == b'\n').all(|line| {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        std::str::from_utf8(line).map_or_else(|error| error.error_len().is_none(), |_| true)
    })
}

fn utf8_fit(bytes: &[u8]) -> Utf8Fit {
    let (mut valid, mut bad, mut short, mut long, mut convincing, mut spots) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    let mut damaged = false;
    for chunk in bytes.utf8_chunks() {
        let mut chars = chunk.valid().chars().peekable();
        while let Some(c) = chars.next() {
            if c.is_ascii() {
                continue;
            }
            valid += c.len_utf8();
            convincing += usize::from(!looks_like_western_pair(c) || chars.peek().is_some_and(char::is_ascii_alphabetic));
            if c.len_utf8() > 2 {
                long += 1;
            } else {
                short += 1;
            }
        }
        bad += chunk.invalid().len();
        spots += usize::from(!chunk.invalid().is_empty() && !(damaged && chunk.valid().is_empty()));
        damaged = !chunk.invalid().is_empty();
    }
    let real = convincing > 0;
    Utf8Fit {
        mostly: real && (valid >= bad * 2 || (long >= 2 && long > short)),
        partly: real && valid >= bad,
        broken: spots > 1 && valid < bad * 4 && !cut_only_at_line_ends(bytes),
    }
}

struct GbkPairs {
    likely: bool,
    western_shaped: bool,
    quote_shaped: bool,
}

fn gbk_pairs(bytes: &[u8]) -> GbkPairs {
    let letter = |at: Option<usize>| at.and_then(|at| bytes.get(at)).is_some_and(u8::is_ascii_alphabetic);
    let punctuation = |byte: u8| matches!(byte, 0x85 | 0x91..=0x97);
    let (mut chinese, mut other, mut shaped, mut at) = (0usize, 0usize, 0usize, 0usize);
    let mut quoted = 0usize;
    while let Some(&lead) = bytes.get(at) {
        if lead.is_ascii() {
            at += 1;
            continue;
        }
        match bytes.get(at + 1) {
            Some(&trail @ (0x40..=0x7e | 0x80..=0xfe)) if (0x81..=0xfe).contains(&lead) => {
                let western = trail.is_ascii()
                    || (punctuation(lead) && punctuation(trail))
                    || (lead >= 0xe0 && (trail >= 0xe0 || punctuation(trail)) && (letter(at.checked_sub(1)) || letter(Some(at + 2))));
                if western {
                    other += 1;
                } else {
                    chinese += 1;
                    let quote = (punctuation(lead) && lead != 0x95) || (punctuation(trail) && (0xc0..=0xdf).contains(&lead));
                    let opening = matches!(lead, 0xa1 | 0xab | 0xbf) && trail >= 0xc0;
                    let in_word = lead >= 0xc0 && trail >= 0xdf && letter(at.checked_sub(1));
                    quoted += usize::from(quote);
                    shaped += usize::from(quote || ((opening || in_word) && letter(Some(at + 2))));
                }
                at += 2;
            }
            _ => {
                other += 1;
                at += 1;
            }
        }
    }
    GbkPairs { likely: chinese > 0 && chinese >= other, western_shaped: shaped == chinese, quote_shaped: quoted == chinese }
}

struct Runs {
    chinese: usize,
    clustered: usize,
    bad: usize,
}

fn chinese_runs(text: &str) -> Runs {
    let mut runs = Runs { chinese: 0, clustered: 0, bad: 0 };
    let mut run = 0usize;
    for ch in text.chars().chain([' ']) {
        if ('\u{3400}'..='\u{9FFF}').contains(&ch) {
            runs.chinese += 1;
            run += 1;
            continue;
        }
        if run > 1 {
            runs.clustered += run;
        }
        run = 0;
        runs.bad += usize::from(ch == '\u{FFFD}');
    }
    runs
}

fn reads_in_runs(text: &str) -> bool {
    let Runs { chinese, clustered, bad } = chinese_runs(text);
    clustered >= 2 && clustered * 4 >= (chinese + bad) * 3 && bad * 3 <= chinese
}

fn strip_word_tags(mut line: &[u8], out: &mut Vec<u8>) {
    while let Some(open) = line.iter().position(|&byte| byte == b'<') {
        out.extend_from_slice(&line[..open]);
        let after = &line[open + 1..];
        let tag = after.iter().take_while(|byte| byte.is_ascii_digit() || matches!(byte, b':' | b'.' | b',' | b'-')).count();
        if tag > 0 && after.get(tag) == Some(&b'>') {
            line = &after[tag + 1..];
            continue;
        }
        out.push(b'<');
        line = after;
    }
    out.extend_from_slice(line);
}

fn strip_line_tags(line: &[u8]) -> &[u8] {
    let mut rest = line.trim_ascii_start();
    while let Some(after_open) = rest.strip_prefix(b"[") {
        let Some(close) = after_open.iter().position(|&byte| byte == b']') else {
            break;
        };
        let tag = &after_open[..close];
        if tag.is_ascii() && tag.iter().any(|&byte| byte == b':' || byte == b',') {
            rest = after_open[close + 1..].trim_ascii_start();
            continue;
        }
        if let Some(colon) = tag.iter().position(|&byte| byte == b':') {
            let key = &tag[..colon];
            let trimmed = after_open.trim_ascii_end();
            if !key.is_empty()
                && key.iter().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
                && let Some(without_close) = trimmed.strip_suffix(b"]")
            {
                return &without_close[colon + 1..];
            }
        }
        break;
    }
    rest
}

fn lyric_body(bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(bytes.len());
    let mut line_buf = Vec::new();
    for raw in bytes.split(|&byte| byte == b'\n') {
        let line = raw.strip_suffix(b"\r").unwrap_or(raw);
        line_buf.clear();
        strip_word_tags(strip_line_tags(line), &mut line_buf);
        if !line_buf.trim_ascii().is_empty() {
            body.extend_from_slice(&line_buf);
            body.push(b'\n');
        }
    }
    body
}

fn chinese_fit(text: &str) -> isize {
    let mut score = (traditional_chars(text) * 2) as isize;
    for letter in text.chars() {
        score += match letter {
            '\u{4e00}'..='\u{9fa5}' => 1,
            '\u{3040}'..='\u{30ff}' | '\u{0400}'..='\u{04ff}' => 3,
            '\u{fffd}' | '\u{e000}'..='\u{f8ff}' => -4,
            _ => 0,
        };
    }
    score
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Guess {
    Gbk,
    Big5,
    Other,
}

fn is_common(letter: char) -> bool {
    static LETTERS: OnceLock<Vec<char>> = OnceLock::new();
    let letters = LETTERS.get_or_init(|| COMMON.chars().collect());
    letters.binary_search(&letter).is_ok() || matches!(letter, '\u{3041}'..='\u{30fe}' | '\u{0410}'..='\u{044f}')
}

fn commonness(text: &str) -> usize {
    text.chars().filter(|letter| is_common(*letter)).count()
}

fn guess(sample: &[u8]) -> Guess {
    let as_gbk = commonness(&gbk().decode(sample).text);
    let as_big5 = commonness(&big5().decode(sample).text);
    match as_gbk.cmp(&as_big5) {
        std::cmp::Ordering::Less => Guess::Big5,
        _ if as_gbk > 0 => Guess::Gbk,
        _ => Guess::Other,
    }
}

fn clean_lines(sample: &[u8], table: &Table) -> Vec<u8> {
    let lines = sample.split(|&byte| byte == b'\n');
    let clean: Vec<&[u8]> = lines.filter(|line| !line.is_ascii() && !table.decode(line).damaged).collect();
    clean.join(&b'\n')
}

fn surely_gbk(sample: &[u8]) -> bool {
    let read = gbk().decode(sample).text;
    let looks_gbk = match guess(&clean_lines(sample, gbk())) {
        Guess::Gbk => true,
        Guess::Big5 => chinese_fit(&read) >= chinese_fit(&big5().decode(sample).text),
        Guess::Other => false,
    };
    looks_gbk && reads_in_runs(&read)
}

fn surely_big5(sample: &[u8]) -> bool {
    let as_big5 = big5().decode(sample);
    let as_gbk = gbk().decode(sample);
    if !reads_in_runs(&as_big5.text) || chinese_fit(&as_big5.text) <= chinese_fit(&as_gbk.text) || surely_gbk(sample) {
        return false;
    }
    let lines = clean_lines(sample, big5());
    let enough = lines.contains(&b'\n') || (!as_big5.damaged && !as_gbk.damaged && traditional_chars(&as_gbk.text) == 0);
    enough && guess(&lines) == Guess::Big5
}

fn wide(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| unit(*pair)).collect();
    String::from_utf16_lossy(&units)
}

pub fn marked(bytes: &[u8]) -> Option<String> {
    match bytes {
        [0xef, 0xbb, 0xbf, rest @ ..] => Some(String::from_utf8_lossy(rest).into_owned()),
        [0xff, 0xfe, rest @ ..] => Some(wide(rest, u16::from_le_bytes)),
        [0xfe, 0xff, rest @ ..] => Some(wide(rest, u16::from_be_bytes)),
        _ => None,
    }
}

pub fn unmarked_wide(bytes: &[u8]) -> Option<String> {
    matches!(bytes, [_, 0, _, 0, ..]).then(|| wide(bytes, u16::from_le_bytes))
}

pub fn decode(bytes: &[u8]) -> String {
    if let Some(text) = marked(bytes) {
        return text;
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    let utf8 = utf8_fit(bytes);
    let pairs = gbk_pairs(bytes);
    let lossy = || String::from_utf8_lossy(bytes).into_owned();
    let lossy_utf8 = utf8.mostly || (!pairs.likely && utf8.partly);
    if lossy_utf8 && !utf8.broken {
        return lossy();
    }
    let body = lyric_body(bytes);
    let sample = if body.is_ascii() { bytes } else { body.as_slice() };
    if lossy_utf8 {
        let whole = !gbk().decode(sample).damaged;
        return if whole && surely_gbk(sample) { gbk().decode(bytes).text } else { lossy() };
    }
    if surely_big5(sample) {
        return big5().decode(bytes).text;
    }
    if pairs.likely {
        let is_western = chinese_runs(&gbk().decode(sample).text).clustered == 0
            && (pairs.quote_shaped || (pairs.western_shaped && guess(sample) == Guess::Other));
        return if is_western { western(bytes) } else { gbk().decode(bytes).text };
    }
    if surely_gbk(sample) { gbk().decode(bytes).text } else { western(bytes) }
}

#[cfg(test)]
mod tests;
