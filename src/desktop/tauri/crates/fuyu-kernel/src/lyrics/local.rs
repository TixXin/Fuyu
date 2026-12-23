use std::{
    borrow::Cow,
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{Encoding, BIG5, GB18030, GBK, WINDOWS_1252};

use super::found::FoundLyrics;
use super::matching::{clean_title, fold, same_artist, variant_conflict};
use super::ttml;

const MAX_FILE_BYTES: u64 = 512 * 1024;

pub(super) fn stem_score(stem: &str, title: &str, artist: &str) -> u8 {
    let playing = title;
    let title = clean_title(playing);
    if title.is_empty() {
        return 0;
    }
    let stem = fold(stem);
    let named = |part: &str| clean_title(part) == title && !variant_conflict(playing, part);
    if let Some((left, right)) = stem.split_once(" - ") {
        if (named(right) && !artist.is_empty() && same_artist(left, artist))
            || (named(left) && !artist.is_empty() && same_artist(right, artist))
        {
            return 2;
        }
    }
    u8::from(named(&stem))
}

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
            if !key.is_empty() && key.iter().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')) {
                if let Some(without_close) = trimmed.strip_suffix(b"]") {
                    return &without_close[colon + 1..];
                }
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
    let mut score = (super::matching::traditional_chars(text) * 2) as isize;
    for ch in text.chars() {
        if ('\u{4E00}'..='\u{9FA5}').contains(&ch) {
            score += 1;
        } else if matches!(ch, '\u{3040}'..='\u{30FF}' | '\u{0400}'..='\u{04FF}') {
            score += 3;
        } else if ch == '\u{FFFD}' || ('\u{E000}'..='\u{F8FF}').contains(&ch) || ch > '\u{FFFF}' {
            score -= 4;
        }
    }
    score
}

fn guess_encoding(sample: &[u8]) -> Option<&'static Encoding> {
    let evidence: Vec<u8> = sample.iter().copied().filter(|&byte| byte != 0xff).collect();
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    detector.feed(&evidence, true).then(|| detector.guess(None, Utf8Detection::Deny))
}

fn clean_lines<'a>(sample: &'a [u8], encoding: &'static Encoding) -> Vec<&'a [u8]> {
    sample
        .split(|&byte| byte == b'\n')
        .filter(|line| !line.is_ascii() && !encoding.decode_without_bom_handling(line).1)
        .collect()
}

fn surely_gbk(sample: &[u8]) -> bool {
    let (gbk, _) = GB18030.decode_without_bom_handling(sample);
    let guess = guess_encoding(&clean_lines(sample, GB18030).join(&b'\n'));
    let looks_gbk = guess == Some(GBK)
        || (guess == Some(BIG5) && chinese_fit(&gbk) >= chinese_fit(&BIG5.decode_without_bom_handling(sample).0));
    looks_gbk && reads_in_runs(&gbk)
}

fn surely_big5(sample: &[u8]) -> bool {
    let (big5, big5_damaged) = BIG5.decode_without_bom_handling(sample);
    let (gbk, gbk_damaged) = GB18030.decode_without_bom_handling(sample);
    if !reads_in_runs(&big5) || chinese_fit(&big5) <= chinese_fit(&gbk) {
        return false;
    }
    if surely_gbk(sample) {
        return false;
    }
    let lines = clean_lines(sample, BIG5);
    let enough = lines.len() > 1 || (!big5_damaged && !gbk_damaged && super::matching::traditional_chars(&gbk) == 0);
    enough && guess_encoding(&lines.join(&b'\n')) == Some(BIG5)
}

fn decode(bytes: &[u8]) -> Cow<'_, str> {
    if let Some((encoding, _)) = Encoding::for_bom(bytes) {
        return encoding.decode_with_bom_removal(bytes).0;
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(text);
    }
    let utf8 = utf8_fit(bytes);
    let pairs = gbk_pairs(bytes);
    let lossy_utf8 = utf8.mostly || (!pairs.likely && utf8.partly);
    if lossy_utf8 && !utf8.broken {
        return String::from_utf8_lossy(bytes);
    }
    let body = lyric_body(bytes);
    let sample = if body.iter().any(|byte| !byte.is_ascii()) { body.as_slice() } else { bytes };
    let read_as = |encoding: &'static Encoding| encoding.decode_without_bom_handling(bytes).0;
    if lossy_utf8 {
        let (_, damaged) = GB18030.decode_without_bom_handling(sample);
        return if !damaged && surely_gbk(sample) { read_as(GB18030) } else { String::from_utf8_lossy(bytes) };
    }
    if surely_big5(sample) {
        return read_as(BIG5);
    }
    if pairs.likely {
        let western = chinese_runs(&GB18030.decode_without_bom_handling(sample).0).clustered == 0
            && (pairs.quote_shaped
                || (pairs.western_shaped && guess_encoding(sample).is_some_and(|guess| guess != GBK && guess != BIG5)));
        return read_as(if western { WINDOWS_1252 } else { GB18030 });
    }
    read_as(if surely_gbk(sample) { GB18030 } else { WINDOWS_1252 })
}

fn read(path: &Path, ttml: bool) -> Option<FoundLyrics> {
    let bytes = fs::read(path).ok()?;
    let text = decode(&bytes).into_owned();
    if ttml {
        return ttml::to_lyrics(&text);
    }
    Some(FoundLyrics { lrc: text, translation: None })
}

pub(super) fn find(folder: &Path, title: &str, artist: &str) -> Option<FoundLyrics> {
    let mut found: Vec<(u8, String, bool, PathBuf)> = Vec::new();
    for entry in fs::read_dir(folder).ok()?.flatten() {
        let path = entry.path();
        let extension = path.extension().map(|extension| extension.to_ascii_lowercase());
        let ttml = extension.as_deref().is_some_and(|extension| extension == "ttml");
        let lrc = extension.as_deref().is_some_and(|extension| extension == "lrc");
        let small = entry.metadata().is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_FILE_BYTES);
        if !(lrc || ttml) || !small {
            continue;
        }
        let Some(stem) = path.file_stem().map(|stem| stem.to_string_lossy().to_string()) else {
            continue;
        };
        let score = stem_score(&stem, title, artist);
        if score > 0 {
            found.push((score, stem, ttml, path));
        }
    }
    let best = found.iter().map(|(score, ..)| *score).max()?;
    let stems: HashSet<&str> = found.iter().filter(|(score, ..)| *score == best).map(|(_, stem, ..)| stem.as_str()).collect();
    if best == 1 && stems.len() > 1 {
        return None;
    }
    let mut candidates: Vec<&(u8, String, bool, PathBuf)> = found.iter().filter(|(score, ..)| *score == best).collect();
    candidates.sort_by(|left, right| left.1.cmp(&right.1).then(right.2.cmp(&left.2)));
    let stem = candidates.first()?.1.clone();
    candidates.iter().filter(|(_, other, ..)| *other == stem).find_map(|(_, _, ttml, path)| read(path, *ttml))
}

#[cfg(test)]
#[path = "local_tests.rs"]
mod tests;
