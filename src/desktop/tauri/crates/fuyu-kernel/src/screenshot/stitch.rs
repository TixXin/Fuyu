const EDGE_POINTS: f64 = 24.0;
const DETAIL: i32 = 10;
const MIN_MATCHES: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    hash: u64,
    detail: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Added(u32),
    Unchanged,
    Lost,
}

pub struct Stitcher {
    width: u32,
    height: u32,
    edge: u32,
    fixed: Option<(u32, u32)>,
    rows: Vec<Row>,
    last: Vec<u8>,
    body: Vec<u8>,
}

fn rows(rgba: &[u8], width: u32, height: u32, edge: u32) -> Vec<Row> {
    let Some(row_bytes) = (width as usize).checked_mul(4).filter(|&bytes| bytes > 0) else {
        return Vec::new();
    };
    let Some(expected) = row_bytes.checked_mul(height as usize) else {
        return Vec::new();
    };
    if height == 0 || rgba.len() < expected {
        return Vec::new();
    }
    let skip = if width > edge.saturating_mul(4) { edge } else { 0 };
    (0..height as usize)
        .map(|y| {
            let line = &rgba[y * row_bytes + skip as usize * 4..(y + 1) * row_bytes - skip as usize * 4];
            let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
            for byte in line {
                hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
            }
            let first = &line[..4.min(line.len())];
            let detail = line.as_chunks::<4>().0.iter().any(|pixel| pixel.iter().zip(first).take(3).any(|(a, b)| (i32::from(*a) - i32::from(*b)).abs() > DETAIL));
            Row { hash, detail }
        })
        .collect()
}

fn edge_pixels(density: f64) -> u32 {
    let density = if density.is_finite() && density > 0.0 { density } else { 1.0 };
    (EDGE_POINTS * density).round() as u32
}

fn fixed_bands(before: &[Row], after: &[Row]) -> Option<(u32, u32)> {
    let height = before.len();
    let top = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    if top == height {
        return None;
    }
    let bottom = before.iter().rev().zip(after.iter().rev()).take_while(|(a, b)| a == b).count();
    let limit = height * 2 / 3;
    let (top, bottom) = if top + bottom > limit { (top.min(limit / 2), bottom.min(limit / 2)) } else { (top, bottom) };
    Some((top as u32, bottom as u32))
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

pub fn transpose(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let (width, height) = (width as usize, height as usize);
    let Some(expected) = width.checked_mul(height).and_then(|pixels| pixels.checked_mul(4)) else {
        return Vec::new();
    };
    if width == 0 || height == 0 || rgba.len() < expected {
        return Vec::new();
    }
    let mut out = vec![0; expected];
    for y in 0..height {
        for x in 0..width {
            let from = (y * width + x) * 4;
            let to = (x * height + y) * 4;
            out[to..to + 4].copy_from_slice(&rgba[from..from + 4]);
        }
    }
    out
}

impl Stitcher {
    pub fn new(width: u32, height: u32, first: Vec<u8>) -> Self {
        let edge = edge_pixels(1.0);
        Self { width, height, edge, fixed: None, rows: rows(&first, width, height, edge), body: Vec::new(), last: first }
    }

    pub fn with_density(mut self, density: f64) -> Self {
        self.edge = edge_pixels(density);
        self.rows = rows(&self.last, self.width, self.height, self.edge);
        self
    }

    pub fn height(&self) -> u32 {
        let Some(row_bytes) = (self.width as usize).checked_mul(4).filter(|&bytes| bytes > 0) else {
            return 0;
        };
        let footer = self.fixed.map_or(0, |(_, bottom)| bottom);
        let body = (self.body.len() / row_bytes) as u32;
        if self.body.is_empty() { self.height } else { body + footer }
    }

    pub fn push(&mut self, frame: Vec<u8>) -> Step {
        if !super::picture::pixels_fit(frame.len(), self.width, self.height) || frame.len() != self.last.len() {
            return Step::Lost;
        }
        let next = rows(&frame, self.width, self.height, self.edge);
        if next == self.rows {
            return Step::Unchanged;
        }
        let (top, bottom) = match self.fixed {
            Some(bands) => bands,
            None => match fixed_bands(&self.rows, &next) {
                Some(bands) => bands,
                None => return Step::Unchanged,
            },
        };
        let Some(shift) = find_shift(&self.rows, &next, top, bottom) else {
            return Step::Lost;
        };
        let Some(row_bytes) = (self.width as usize).checked_mul(4).filter(|&bytes| bytes > 0) else {
            return Step::Lost;
        };
        if self.fixed.is_none() {
            self.fixed = Some((top, bottom));
            self.body.extend_from_slice(&self.last[..(self.height - bottom) as usize * row_bytes]);
        }
        let end = (self.height - bottom) as usize;
        self.body.extend_from_slice(&frame[(end - shift as usize) * row_bytes..end * row_bytes]);
        self.rows = next;
        self.last = frame;
        Step::Added(shift)
    }

    pub fn band(&self) -> u32 {
        let (top, bottom) = self.fixed.unwrap_or((0, 0));
        self.height.saturating_sub(top + bottom)
    }

    fn row(&self, y: u32) -> &[u8] {
        let Some(row_bytes) = (self.width as usize).checked_mul(4).filter(|&bytes| bytes > 0) else {
            return &[];
        };
        let body_rows = (self.body.len() / row_bytes) as u32;
        let (source, at) = match self.fixed {
            Some((_, bottom)) if y >= body_rows => (&self.last, (self.height.saturating_sub(bottom) + y - body_rows) as usize),
            Some(_) => (&self.body, y as usize),
            None => (&self.last, y as usize),
        };
        at.checked_mul(row_bytes)
            .and_then(|start| start.checked_add(row_bytes).and_then(|end| source.get(start..end)))
            .unwrap_or_default()
    }

    pub fn tail_preview(&self, width: u32, max_height: u32) -> (u32, u32, Vec<u8>) {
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
            let source_y = ((first + (f64::from(y) + 0.5) / scale) as u32).min(total - 1);
            let row = self.row(source_y);
            for x in 0..width {
                let source_x = (((f64::from(x) + 0.5) / scale) as usize).min(self.width as usize - 1);
                let pixel = row.get(source_x * 4..source_x * 4 + 4).unwrap_or(&[0, 0, 0, 0]);
                out.extend_from_slice(pixel);
            }
        }
        (width, height, out)
    }

    pub fn finish(self) -> (u32, u32, Vec<u8>) {
        let Some(row_bytes) = (self.width as usize).checked_mul(4).filter(|&bytes| bytes > 0) else {
            return (0, 0, Vec::new());
        };
        let Some((_, bottom)) = self.fixed else {
            return (self.width, self.height, self.last);
        };
        let mut out = self.body;
        if let Some(tail) = (self.height.saturating_sub(bottom) as usize).checked_mul(row_bytes).and_then(|start| self.last.get(start..)) {
            out.extend_from_slice(tail);
        }
        let height = (out.len() / row_bytes) as u32;
        (self.width, height, out)
    }
}
