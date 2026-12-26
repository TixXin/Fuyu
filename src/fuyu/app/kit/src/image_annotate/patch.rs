use std::collections::BTreeMap;

use super::{
    letters::Letters,
    mark::{Dot, Kind, Mark, Span},
    paint::Picture,
};

pub const PATCH_LINE: f32 = 1.2;

const SHRINK: f32 = 0.9;
const SMALLEST: f32 = 8.0;
const SPACE: f32 = 0.28;

pub fn patch_pad(size: f32) -> f32 {
    (size * 0.1).round().max(1.0)
}

fn wide(letter: char) -> bool {
    matches!(u32::from(letter), 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF)
}

fn tokens(text: &str) -> Vec<&str> {
    let kind = |letter: char| if letter.is_whitespace() { 0 } else if wide(letter) { 1 } else { 2 };
    let mut found = Vec::new();
    let mut start = 0;
    let mut before = None;
    for (at, letter) in text.char_indices() {
        let now = kind(letter);
        if before.is_some_and(|before| before != now || now == 1) {
            found.push(&text[start..at]);
            start = at;
        }
        before = Some(now);
    }
    if start < text.len() {
        found.push(&text[start..]);
    }
    found
}

fn wrap(text: &str, width: f32, size: f32, letters: &dyn Letters) -> Vec<String> {
    let mut known = BTreeMap::new();
    let mut lines = Vec::new();
    let (mut line, mut used, mut gap) = (String::new(), 0.0_f32, false);
    for token in tokens(text) {
        if token.trim().is_empty() {
            gap = !line.is_empty();
            continue;
        }
        let long = *known.entry(token).or_insert_with(|| letters.mask(token, size).map_or_else(|| token.chars().count() as f32 * size * 0.6, |mask| mask.width as f32));
        let space = if gap { size * SPACE } else { 0.0 };
        if !line.is_empty() && used + space + long > width {
            lines.push(std::mem::take(&mut line));
            used = 0.0;
        } else if gap {
            line.push(' ');
            used += space;
        }
        line.push_str(token);
        used += long;
        gap = false;
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn fit(text: &str, width: f32, height: f32, start: f32, letters: &dyn Letters) -> (f32, Vec<String>) {
    let smallest = (start * 0.4).max(SMALLEST);
    let mut size = start.max(smallest);
    loop {
        let lines = wrap(text, width, size, letters);
        if lines.len() as f32 * size * PATCH_LINE <= height || size <= smallest {
            return (size, lines);
        }
        size = (size * SHRINK).max(smallest);
    }
}

fn ground(picture: &Picture, area: Span) -> u32 {
    let (width, height) = (picture.width() as i64, picture.height() as i64);
    let mut found: BTreeMap<u16, (u32, [u32; 3])> = BTreeMap::new();
    let mut sample = |x: i64, y: i64| {
        if x < 0 || y < 0 || x >= width || y >= height {
            return;
        }
        let at = (y * width + x) as usize * 4;
        let pixel = &picture.pixels[at..at + 3];
        let key = (u16::from(pixel[0] >> 4) << 8) | (u16::from(pixel[1] >> 4) << 4) | u16::from(pixel[2] >> 4);
        let bucket = found.entry(key).or_default();
        bucket.0 += 1;
        for (sum, channel) in bucket.1.iter_mut().zip(pixel) {
            *sum += u32::from(*channel);
        }
    };
    let (left, top, right, bottom) = (area.x as i64, area.y as i64, area.right() as i64, area.bottom() as i64);
    for x in left..=right {
        sample(x, top);
        sample(x, bottom);
    }
    for y in top..=bottom {
        sample(left, y);
        sample(right, y);
    }
    found.values().max_by_key(|bucket| bucket.0).map_or(0x00ff_ffff, |(count, sums)| {
        sums.iter().fold(0, |color, sum| (color << 8) | ((sum + count / 2) / count))
    })
}

impl Mark {
    pub fn patch(area: Span, text: &str, size: f32, picture: &Picture, letters: &dyn Letters) -> Self {
        let size = if size.is_finite() { size.clamp(SMALLEST, 512.0) } else { SMALLEST };
        let pad = patch_pad(size);
        let (size, lines) = fit(text.trim(), area.width - pad * 2.0, area.height - pad * 2.0, size, letters);
        let (from, to) = (Dot::new(area.x, area.y), Dot::new(area.right(), area.bottom()));
        Self { color: ground(picture, area), size, kind: Kind::Patch { from, to, lines } }
    }
}
