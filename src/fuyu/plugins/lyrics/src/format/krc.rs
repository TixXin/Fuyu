use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_contracts_media::lyrics::{Line, Word};
use serde_json::Value;

use super::{MAX_TEXT_BYTES, sung, without_mark};
use crate::found::{Found, worded};
use crate::inflate::unzip;

pub const KEY: [u8; 16] = [0x40, 0x47, 0x61, 0x77, 0x5e, 0x32, 0x74, 0x47, 0x51, 0x36, 0x31, 0x2d, 0xce, 0xd2, 0x6e, 0x69];

pub fn masked(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().zip(KEY.iter().cycle()).map(|(byte, key)| byte ^ key).collect()
}

pub fn decrypt(file: &[u8]) -> Option<String> {
    let text = unzip(&masked(file.strip_prefix(b"krc1")?), MAX_TEXT_BYTES)?;
    Some(without_mark(&String::from_utf8(text).ok()?).to_owned())
}

pub fn decrypt_base64(content: &str) -> Option<String> {
    decrypt(&STANDARD.decode(content.trim()).ok()?)
}

pub fn header<'a>(krc: &'a str, name: &str) -> Option<&'a str> {
    krc.lines().find_map(|line| {
        let (key, value) = line.trim().strip_prefix('[')?.strip_suffix(']')?.split_once(':')?;
        (key == name).then(|| value.trim())
    })
}

fn word_of(line_ms: u64, piece: &str) -> Option<Word> {
    let (timing, text) = piece.split_once('>')?;
    let mut numbers = timing.split(',').map(|number| number.trim().parse::<u64>());
    let (from, lasts) = (numbers.next()?.ok()?, numbers.next()?.ok()?);
    Some(sung(line_ms.saturating_add(from), lasts, text))
}

fn line_of(line: &str) -> Option<Line> {
    let (timing, words) = line.trim().strip_prefix('[')?.split_once(']')?;
    let from_ms = timing.split_once(',')?.0.parse().ok()?;
    let mut pieces = words.split('<');
    let mut bare = pieces.next().unwrap_or_default().to_owned();
    let pieces: Vec<&str> = pieces.collect();
    for piece in &pieces {
        bare.push_str(piece.split_once('>').map_or("", |(_, text)| text));
    }
    Some(worded(from_ms, &bare, pieces.iter().filter_map(|piece| word_of(from_ms, piece)).collect()))
}

pub fn translations(krc: &str) -> Option<Vec<String>> {
    let encoded = header(krc, "language")?;
    let decoded = STANDARD.decode(encoded).ok()?;
    let json: Value = serde_json::from_str(std::str::from_utf8(&decoded).ok()?).ok()?;
    let translation = json["content"].as_array()?.iter().find(|content| content["type"] == 1)?;
    let lines = translation["lyricContent"].as_array()?.iter();
    let lines: Vec<String> = lines.map(|words| words[0].as_str().unwrap_or_default().trim().to_owned()).collect();
    (!lines.is_empty()).then_some(lines)
}

pub fn read(krc: &str, title: &str) -> Option<Found> {
    let mut lines: Vec<Line> = krc.lines().filter_map(line_of).collect();
    for (line, translation) in lines.iter_mut().zip(translations(krc).unwrap_or_default()) {
        if !line.text.is_empty() && translation != "//" && translation != line.text {
            line.translation = translation;
        }
    }
    Found::without_credits(lines, title)
}
