use std::collections::BTreeMap;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::pieces::Text;
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{Contents, Fs, Read};
use serde_json::{Map, Value};

use crate::save::civil;

const SETTINGS_FILE: &str = "settings.json";
const SCREENSHOT_SETTINGS_KEY: &str = "fuyu-screenshot-settings";
const ANNOTATION_KEY: &str = "fuyu-screenshot-annotation";
pub(super) const ISLAND_SETTINGS_KEY: &str = "fuyu-settings";
pub(super) const PIECE: u64 = 1 << 20;
const MAX_SETTINGS_BYTES: u64 = 4 << 20;
const MAX_FOLDER_CHARS: usize = 1024;
const MAX_FILE_NAME_CHARS: usize = 120;
pub(super) const DEFAULT_COLOR_HEX: &str = "FF3B30";
const PALETTE: [&str; 8] = ["FF3B30", "FF9500", "FFCC00", "34C759", "007AFF", "AF52DE", "000000", "FFFFFF"];
const AFTER_SELECTS: [&str; 4] = ["toolbar", "copy", "save", "both"];
const SAVE_FORMATS: [&str; 3] = ["png", "jpeg", "webp"];
const FILLS: [&str; 3] = ["none", "soft", "solid"];
const LEVELS: [&str; 3] = ["thin", "medium", "thick"];
const DELAYS: [i64; 3] = [3, 5, 10];
const CARDS: [i64; 6] = [0, 3, 5, 8, 15, 30];
const HISTORY_DAYS: [i64; 5] = [0, 1, 7, 30, 90];

#[derive(Default, PartialEq, Eq, Debug)]
pub struct Choices {
    pub settings: BTreeMap<String, Value>,
    pub collapsed_hints: bool,
    pub custom_color: Option<u32>,
}

pub(super) fn int_of(value: Option<&Value>) -> Option<i64> {
    let value = value?;
    value.as_i64().or_else(|| {
        let num = value.as_f64()?;
        (num.is_finite() && num.fract() == 0.0).then_some(num as i64)
    })
}

fn parse_object(values: &BTreeMap<String, String>, key: &str) -> Map<String, Value> {
    let Some(raw) = values.get(key) else {
        return Map::new();
    };
    match serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

fn parse_hex_color(raw: &str) -> Option<(String, u32)> {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let upper = hex.to_ascii_uppercase();
    let rgb = u32::from_str_radix(&upper, 16).ok()?;
    let mapped = if upper == "0A84FF" { "007AFF".to_owned() } else { upper };
    Some((mapped, rgb))
}

pub fn carried(values: &BTreeMap<String, String>, no_history_put_back: bool) -> Choices {
    let shots = parse_object(values, SCREENSHOT_SETTINGS_KEY);
    let annot = parse_object(values, ANNOTATION_KEY);
    let island = parse_object(values, ISLAND_SETTINGS_KEY);
    let mut out = Choices::default();

    if let Some(after) = shots.get("afterSelect").and_then(Value::as_str).filter(|s| AFTER_SELECTS.contains(s)) {
        out.settings.insert("afterSelect".to_owned(), Value::String(after.to_owned()));
    }
    if let Some(delay) = int_of(shots.get("delaySeconds")).filter(|n| DELAYS.contains(n)) {
        out.settings.insert("delaySeconds".to_owned(), Value::from(delay));
    }
    if let Some(folder) = shots.get("saveFolder").and_then(Value::as_str) {
        let folder = folder.trim();
        if folder.chars().count() <= MAX_FOLDER_CHARS {
            out.settings.insert("saveFolder".to_owned(), Value::String(folder.to_owned()));
        }
    }
    if let Some(format) = shots.get("saveFormat").and_then(Value::as_str).filter(|s| SAVE_FORMATS.contains(s)) {
        out.settings.insert("saveFormat".to_owned(), Value::String(format.to_owned()));
    }
    if let Some(name) = shots.get("fileName").and_then(Value::as_str) {
        let name = name.trim();
        if name.chars().count() <= MAX_FILE_NAME_CHARS {
            out.settings.insert("fileName".to_owned(), Value::String(name.to_owned()));
        }
    }
    let version = int_of(shots.get("version"));
    if let Some(card) = int_of(shots.get("cardSeconds")).filter(|n| CARDS.contains(n))
        && (version == Some(2) || (version.is_none() && card != 8))
    {
        out.settings.insert("cardSeconds".to_owned(), Value::from(card));
    }
    let raw_days = int_of(shots.get("historyDays")).filter(|n| HISTORY_DAYS.contains(n));
    if no_history_put_back && matches!(raw_days, None | Some(7)) {
        out.settings.insert("historyDays".to_owned(), Value::from(0));
    } else if let Some(days) = raw_days {
        out.settings.insert("historyDays".to_owned(), Value::from(days));
    }
    if let Some(text) = shots.get("historyText").and_then(Value::as_bool) {
        out.settings.insert("historyText".to_owned(), Value::Bool(text));
    }
    if let Some(print) = shots.get("printScreen").and_then(Value::as_bool) {
        out.settings.insert("printScreen".to_owned(), Value::Bool(print));
    }
    match shots.get("shortcutPanel") {
        Some(Value::String(state)) if state == "off" => {
            out.settings.insert("shortcutPanel".to_owned(), Value::Bool(false));
        }
        Some(Value::String(state)) if state == "open" => {
            out.settings.insert("shortcutPanel".to_owned(), Value::Bool(true));
        }
        Some(Value::String(state)) if state == "collapsed" => {
            out.settings.insert("shortcutPanel".to_owned(), Value::Bool(true));
            out.collapsed_hints = true;
        }
        Some(Value::Bool(shown)) => {
            out.settings.insert("shortcutPanel".to_owned(), Value::Bool(*shown));
        }
        _ => {}
    }
    if let Some(guides) = island.get("screenshotGuides").and_then(Value::as_bool) {
        out.settings.insert("guides".to_owned(), Value::Bool(guides));
    }
    if let Some((color, rgb)) = annot.get("color").and_then(Value::as_str).and_then(parse_hex_color) {
        if PALETTE.contains(&color.as_str()) {
            out.settings.insert("color".to_owned(), Value::String(color));
        } else {
            out.custom_color = Some(rgb);
        }
    }
    let level = match annot.get("level") {
        Some(value) if int_of(Some(value)) == Some(0) => Some("thin"),
        Some(value) if int_of(Some(value)) == Some(1) => Some("medium"),
        Some(value) if int_of(Some(value)) == Some(2) => Some("thick"),
        Some(Value::String(word)) => LEVELS.into_iter().find(|known| *known == word.as_str()),
        _ => None,
    };
    if let Some(level) = level {
        out.settings.insert("level".to_owned(), Value::String(level.to_owned()));
    }
    if let Some(fill) = annot.get("fill").and_then(Value::as_str).filter(|s| FILLS.contains(s)) {
        out.settings.insert("fill".to_owned(), Value::String(fill.to_owned()));
    }
    if let Some(boxed) = annot.get("box").and_then(Value::as_bool) {
        out.settings.insert("boxed".to_owned(), Value::Bool(boxed));
    }
    out
}

fn civil_ms(year: i64, month: u32, day: u32, hour: u32, min: u32, sec: u32) -> Option<u64> {
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 59 {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (i64::from(month) + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + i64::from(hour) * 3_600 + i64::from(min) * 60 + i64::from(sec);
    let ms = u64::try_from(secs).ok()?.checked_mul(1_000)?;
    let expected = (format!("{year:04}-{month:02}-{day:02}"), format!("{hour:02}-{min:02}-{sec:02}"));
    (civil(ms) == expected).then_some(ms)
}

fn rfc3339_ms(text: &str) -> Option<i64> {
    let text = text.trim();
    let bytes = text.as_bytes();
    if bytes.len() < 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't' | b' ')
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    let year: i64 = text[0..4].parse().ok()?;
    let month: u32 = text[5..7].parse().ok()?;
    let day: u32 = text[8..10].parse().ok()?;
    let hour: u32 = text[11..13].parse().ok()?;
    let min: u32 = text[14..16].parse().ok()?;
    let sec: u32 = text[17..19].parse().ok()?;
    let base = i64::try_from(civil_ms(year, month, day, hour, min, sec)?).ok()?;
    let mut rest = &text[19..];
    let mut frac_ms = 0_i64;
    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits = after_dot.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let mut scale = 100_i64;
        for b in after_dot.bytes().take(3) {
            frac_ms += i64::from(b - b'0') * scale;
            scale /= 10;
        }
        rest = &after_dot[digits..];
    }
    let offset_ms = if matches!(rest, "Z" | "z") {
        0_i64
    } else {
        let sign = rest.bytes().next().filter(|b| matches!(b, b'+' | b'-'))?;
        let tail = &rest[1..];
        let (oh, om) = tail.split_once(':').or_else(|| (tail.len() == 4).then(|| (&tail[..2], &tail[2..])))?;
        let oh: i64 = oh.parse().ok()?;
        let om: i64 = om.parse().ok()?;
        if oh > 23 || om > 59 {
            return None;
        }
        let mins = oh * 60 + om;
        (if sign == b'+' { -mins } else { mins }) * 60_000
    };
    Some(base + frac_ms + offset_ms)
}

pub fn filename_time_ms(name: &str, now_ms: u64, local_ms: u64) -> Option<u64> {
    let bytes = name.as_bytes();
    if bytes.len() < 19 {
        return None;
    }
    for start in 0..=bytes.len() - 19 {
        let slice = &bytes[start..start + 19];
        let shaped = slice[4] == b'-'
            && slice[7] == b'-'
            && matches!(slice[10], b'_' | b' ' | b'-' | b'T')
            && slice[13] == b'-'
            && slice[16] == b'-'
            && [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18].into_iter().all(|i| slice[i].is_ascii_digit());
        if !shaped {
            continue;
        }
        let part = &name[start..start + 19];
        let local_file = civil_ms(
            part[0..4].parse().ok()?,
            part[5..7].parse().ok()?,
            part[8..10].parse().ok()?,
            part[11..13].parse().ok()?,
            part[14..16].parse().ok()?,
            part[17..19].parse().ok()?,
        );
        if let Some(local_file) = local_file {
            return Some((local_file + now_ms).saturating_sub(local_ms));
        }
    }
    None
}

pub(super) async fn read_limited_text(fs: &dyn Fs, path: &str, limit: u64) -> Result<Option<String>, Failure> {
    let mut text = Text::default();
    loop {
        let request = Read::new(path.to_owned()).with_offset(text.read()).with_length(Some(PIECE)).with_blob(false);
        match fs.read(Caller::default(), request).await {
            Ok(Contents { content: Content::Bytes(Bytes(more)), size, .. }) => {
                if size > limit {
                    return Ok(None);
                }
                let Some(done) = text.add(&more, size) else {
                    return Ok(None);
                };
                if done {
                    return Ok(Some(text.done()));
                }
            }
            Ok(Contents { content: Content::Text(whole), size, .. }) => {
                return Ok((size <= limit).then_some(whole));
            }
            Ok(_) => return Ok(None),
            Err(failure) if failure.code == Failure::NOT_FOUND && text.read() == 0 => return Ok(None),
            Err(failure) => return Err(failure),
        }
    }
}

pub(super) async fn no_history_in_settings_file(fs: &dyn Fs, home: &str) -> Result<bool, Failure> {
    let path = format!("{home}/{SETTINGS_FILE}");
    let Some(raw) = read_limited_text(fs, &path, MAX_SETTINGS_BYTES).await? else {
        return Ok(false);
    };
    let Ok(Value::Object(file)) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
        return Ok(false);
    };
    let Some(Value::Object(newer)) = file.get("newerValues") else {
        return Ok(false);
    };
    if newer.get("noScreenshotHistory").and_then(Value::as_bool) != Some(true) {
        return Ok(false);
    }
    let put_back = newer
        .get("putBack")
        .and_then(|put| put.get("noScreenshotHistory"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if put_back {
        return Ok(true);
    }
    let file_at = file.get("exportedAt").and_then(Value::as_str).and_then(rfc3339_ms);
    let kept_at = newer.get("exportedAt").and_then(Value::as_str).and_then(rfc3339_ms);
    Ok(file_at.zip(kept_at).is_some_and(|(written, kept)| written > kept))
}
