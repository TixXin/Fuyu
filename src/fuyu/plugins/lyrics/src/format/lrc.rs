use fuyu_contracts_media::lyrics::{Line, Word};

use super::MAX_TEXT_BYTES;
use crate::found::{Found, line_bytes, plain, translate, worded};

const MOST_LINES_BYTES: usize = 8 * MAX_TEXT_BYTES;

struct Tag {
    ms: u64,
    from: usize,
    until: usize,
}

fn number(text: &str, longest: usize) -> Option<u64> {
    let fits = !text.is_empty() && text.len() <= longest && text.bytes().all(|byte| byte.is_ascii_digit());
    fits.then(|| text.parse().ok()).flatten()
}

fn time_ms(tag: &str) -> Option<u64> {
    let (minutes, rest) = tag.split_once(':')?;
    let (seconds, fraction) = rest.split_once(['.', ':']).unwrap_or((rest, "0"));
    let scale = [100, 10, 1].get(fraction.len().checked_sub(1)?)?;
    Some(number(minutes, 3)? * 60_000 + number(seconds, 2)? * 1_000 + number(fraction, 3)? * scale)
}

fn tags(text: &str, open: char, close: char) -> Vec<Tag> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = text[at..].find(open).map(|start| at + start) {
        at = start + 1;
        let inside = text[at..].bytes().take(12).position(|byte| byte == close as u8);
        if let Some((end, ms)) = inside.and_then(|end| Some((at + end + 1, time_ms(&text[at..at + end])?))) {
            found.push(Tag { ms, from: start, until: end });
            at = end;
        }
    }
    found
}

fn line_of(from_ms: u64, text: &str) -> Line {
    let marks = tags(text, '<', '>');
    let Some(first) = marks.first() else { return plain(from_ms, text) };
    let mut words = vec![Word::new().with_text(text[..first.from].to_owned()).with_from_ms(from_ms).with_until_ms(first.ms)];
    for (index, mark) in marks.iter().enumerate() {
        let next = marks.get(index + 1);
        let word = &text[mark.until..next.map_or(text.len(), |next| next.from)];
        words.push(Word::new().with_text(word.to_owned()).with_from_ms(mark.ms).with_until_ms(next.map_or(mark.ms, |next| next.ms)));
    }
    if words[0].text.trim().is_empty() {
        words.remove(0);
    }
    let bare: String = words.iter().map(|word| word.text.as_str()).collect();
    let line = worded(from_ms, &bare, words);
    let open = marks.last().is_some_and(|last| !text[last.until..].trim().is_empty());
    let until = line.until_ms.filter(|_| !open);
    line.with_until_ms(until)
}

fn offset_of(line: &str) -> Option<i64> {
    let inside = line.strip_prefix('[')?.strip_suffix(']')?;
    let (name, value) = inside.split_once(':')?;
    let value = value.trim();
    name.eq_ignore_ascii_case("offset").then(|| value.strip_prefix('+').unwrap_or(value).parse().ok()).flatten()
}

pub fn lines(text: &str) -> Vec<Line> {
    let mut offset = 0i64;
    let mut lines = Vec::new();
    let mut room = MOST_LINES_BYTES;
    for raw in text.lines() {
        if let Some(found) = offset_of(raw.trim()) {
            offset = found;
            continue;
        }
        let times = tags(raw, '[', ']');
        let Some(first) = times.first() else { continue };
        let mut rest = String::with_capacity(raw.len());
        let mut at = 0;
        for tag in &times {
            rest.push_str(&raw[at..tag.from]);
            at = tag.until;
        }
        rest.push_str(&raw[at..]);
        let line = line_of(first.ms, &rest);
        let bytes = line_bytes(&line, true);
        for tag in &times {
            let Some(left) = room.checked_sub(bytes) else { break };
            room = left;
            lines.push(shifted(&line, |ms| (ms + tag.ms).saturating_sub(first.ms)));
        }
    }
    let early = |ms: u64| ms.saturating_add_signed(offset.saturating_neg());
    lines.iter().map(|line| shifted(line, early)).collect()
}

fn shifted(line: &Line, moved: impl Fn(u64) -> u64) -> Line {
    let mut line = line.clone();
    line.from_ms = moved(line.from_ms);
    line.until_ms = line.until_ms.map(&moved);
    for word in &mut line.words {
        (word.from_ms, word.until_ms) = (moved(word.from_ms), moved(word.until_ms));
    }
    line
}

pub fn read(text: &str, translation: &str) -> Option<Found> {
    let mut lines = lines(text);
    translate(&mut lines, &self::lines(translation));
    Found::of(lines)
}
