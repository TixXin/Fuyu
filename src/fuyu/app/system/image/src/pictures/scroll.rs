use app_system_base::{Error, Result};
use fuyu_system_image::MAX_DECODED;

use crate::load::check_size;

const DETAIL: i32 = 10;
const MIN_MATCHES: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    hash: u64,
    detail: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Unchanged,
    Added(u32),
    Lost,
}

pub struct Scroller {
    width: u32,
    height: u32,
    edge: u32,
    fixed: Option<(u32, u32)>,
    rows: Vec<Row>,
    last: Vec<u8>,
    body: Vec<u8>,
}

fn rows(rgba: &[u8], width: u32, edge: u32) -> Vec<Row> {
    let row_bytes = width as usize * 4;
    let skip = if width > edge.saturating_mul(4) {
        edge as usize * 4
    } else {
        0
    };
    rgba.chunks_exact(row_bytes)
        .map(|whole| {
            let line = &whole[skip..row_bytes - skip];
            let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
            for byte in line {
                hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
            }
            let first = &line[..4.min(line.len())];
            let detail = line.as_chunks::<4>().0.iter().any(|pixel| {
                pixel
                    .iter()
                    .zip(first)
                    .take(3)
                    .any(|(a, b)| (i32::from(*a) - i32::from(*b)).abs() > DETAIL)
            });
            Row { hash, detail }
        })
        .collect()
}

fn fixed_bands(before: &[Row], after: &[Row]) -> Option<(u32, u32)> {
    let height = before.len();
    let top = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    if top == height {
        return None;
    }
    let bottom = before
        .iter()
        .rev()
        .zip(after.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let limit = height * 2 / 3;
    let (top, bottom) = if top + bottom > limit {
        (top.min(limit / 2), bottom.min(limit / 2))
    } else {
        (top, bottom)
    };
    Some((top as u32, bottom as u32))
}

fn varies(rows: &[Row], y: usize) -> bool {
    let here = rows[y].hash;
    (y > 0 && rows[y - 1].hash != here) || (y + 1 < rows.len() && rows[y + 1].hash != here)
}

fn same_place(before: &[Row], after: &[Row], top: u32, bottom: u32) -> bool {
    let (start, end) = (top as usize, before.len() - bottom as usize);
    let (mut matches, mut misses) = (0usize, 0usize);
    for y in start..end {
        let old = before[y];
        if (!old.detail && !after[y].detail) || (!varies(before, y) && !varies(after, y)) {
            continue;
        }
        if old.hash == after[y].hash {
            matches += 1;
        } else {
            misses += 1;
        }
    }
    matches >= MIN_MATCHES && misses * 3 <= matches
}

fn find_shift(before: &[Row], after: &[Row], top: u32, bottom: u32) -> Option<u32> {
    let (start, end) = (top as usize, before.len() - bottom as usize);
    let band = end.saturating_sub(start);
    if band < 8 {
        return None;
    }
    let mut best: Option<(i64, u32)> = None;
    for shift in 1..=(band * 3 / 4) {
        let (mut matches, mut misses) = (0usize, 0usize);
        for y in start..end - shift {
            let old = before[y + shift];
            if !old.detail {
                continue;
            }
            if old.hash == after[y].hash {
                matches += 1;
            } else {
                misses += 1;
            }
        }
        if matches < MIN_MATCHES || misses * 10 > matches {
            continue;
        }
        let score = matches as i64 - 4 * misses as i64;
        if best.is_none_or(|(top_score, _)| score > top_score) {
            best = Some((score, shift as u32));
        }
    }
    best.map(|(_, shift)| shift)
}

impl Scroller {
    pub fn max_height(width: u32) -> u32 {
        (MAX_DECODED / (u64::from(width.max(1)) * 4)) as u32
    }

    pub fn new(width: u32, height: u32, first: Vec<u8>) -> Self {
        let edge = (width / 40).clamp(24, 48);
        Self {
            width,
            height,
            edge,
            fixed: None,
            rows: rows(&first, width, edge),
            body: Vec::new(),
            last: first,
        }
    }

    pub fn band(&self) -> u32 {
        let (top, bottom) = self.fixed.unwrap_or((0, 0));
        self.height.saturating_sub(top + bottom)
    }

    pub fn tail(&self, width: u32, max_height: u32) -> (u32, u32, Vec<u8>) {
        let total = self.height();
        if self.width == 0 || total == 0 {
            return (0, 0, Vec::new());
        }
        let width = width.clamp(1, self.width);
        let scale = f64::from(width) / f64::from(self.width);
        let height = ((f64::from(total) * scale).round() as u32).clamp(1, max_height.max(1));
        let first = f64::from(total) - f64::from(height) / scale;
        let mut out = Vec::with_capacity(width as usize * height as usize * 4);
        for y in 0..height {
            let source = ((first + (f64::from(y) + 0.5) / scale).max(0.0) as u32).min(total - 1);
            let row = self.line(source);
            for x in 0..width {
                let across = (((f64::from(x) + 0.5) / scale) as usize).min(self.width as usize - 1);
                out.extend_from_slice(row.get(across * 4..across * 4 + 4).unwrap_or(&[0; 4]));
            }
        }
        (width, height, out)
    }

    fn line(&self, y: u32) -> &[u8] {
        let row = self.width as usize * 4;
        let (from, at) = if self.body.is_empty() {
            (&self.last, y as usize)
        } else {
            let body = self.body.len() / row;
            if (y as usize) < body {
                (&self.body, y as usize)
            } else {
                let bottom = self.fixed.map_or(0, |(_, bottom)| bottom);
                (&self.last, (self.height - bottom) as usize + y as usize - body)
            }
        };
        from.get(at * row..(at + 1) * row).unwrap_or(&[])
    }

    pub fn height(&self) -> u32 {
        if self.body.is_empty() {
            return self.height;
        }
        let footer = self.fixed.map_or(0, |(_, bottom)| bottom);
        (self.body.len() / (self.width as usize * 4)) as u32 + footer
    }

    pub fn push(&mut self, frame: Vec<u8>) -> Step {
        self.try_push(frame, None).unwrap_or(Step::Lost)
    }

    pub fn try_push(&mut self, frame: Vec<u8>, limit: Option<u32>) -> Result<Step> {
        let height = self.height();
        let limit = limit.map(|rows| rows.min(Self::max_height(self.width)));
        if limit.is_some_and(|rows| height >= rows) {
            return Ok(Step::Unchanged);
        }
        let pixels = u64::from(self.width) * u64::from(self.height);
        if frame.len() != self.last.len() || pixels.checked_mul(4) != Some(frame.len() as u64) {
            return Ok(Step::Lost);
        }
        let next = rows(&frame, self.width, self.edge);
        if next == self.rows {
            return Ok(Step::Unchanged);
        }
        let (top, bottom) = match self.fixed {
            Some((top, bottom)) => {
                if same_place(&self.rows, &next, top, bottom) {
                    return Ok(Step::Unchanged);
                }
                (top, bottom)
            }
            None => match fixed_bands(&self.rows, &next) {
                Some(bands) => bands,
                None => return Ok(Step::Unchanged),
            },
        };
        let Some(shift) = find_shift(&self.rows, &next, top, bottom) else {
            if self.fixed.is_none() && same_place(&self.rows, &next, 0, 0) {
                return Ok(Step::Unchanged);
            }
            return Ok(Step::Lost);
        };
        let added = limit.map_or(shift, |rows| shift.min(rows - height));
        let total = u64::from(height) + u64::from(added);
        check_size(self.width.into(), total)?;
        let row_bytes = self.width as usize * 4;
        let bytes = total as usize * row_bytes;
        if bytes > self.body.capacity() {
            let ceiling = limit.unwrap_or_else(|| Self::max_height(self.width)) as usize * row_bytes;
            let growth = self.body.capacity().saturating_mul(2).min(ceiling);
            self.body
                .try_reserve_exact(bytes.max(growth) - self.body.len())
                .map_err(|_| Error::failed("not enough memory for the stitched picture"))?;
        }
        if self.fixed.is_none() {
            self.fixed = Some((top, bottom));
            self.body
                .extend_from_slice(&self.last[..(self.height - bottom) as usize * row_bytes]);
        }
        let start = (self.height - bottom - shift) as usize;
        self.body
            .extend_from_slice(&frame[start * row_bytes..(start + added as usize) * row_bytes]);
        self.rows = next;
        self.last = frame;
        Ok(Step::Added(added))
    }

    pub fn finish(self) -> (u32, Vec<u8>) {
        let Some((_, bottom)) = self.fixed else {
            return (self.height, self.last);
        };
        let row_bytes = self.width as usize * 4;
        let mut out = self.body;
        out.extend_from_slice(&self.last[(self.height - bottom) as usize * row_bytes..]);
        ((out.len() / row_bytes) as u32, out)
    }
}
