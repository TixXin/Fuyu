use fuyu_system_image::Rect;

use crate::mood::PetMood;

pub const HEADER_BYTES: usize = 30;
pub const MAX_SHEET_WIDTH: u32 = 3072;
pub const MAX_SHEET_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
pub const COLUMNS: u32 = 8;
pub const CELL_WIDTH: u32 = 192;
pub const CELL_HEIGHT: u32 = 208;
const ROW_COUNTS: [u32; 2] = [9, 11];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Webp,
}

impl ImageFormat {
    pub const fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Webp => "image/webp",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageHeader {
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
}

pub fn parse_header(bytes: &[u8]) -> Option<ImageHeader> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16)? == b"IHDR" {
        let width = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
        let height = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
        return Some(ImageHeader {
            format: ImageFormat::Png,
            width,
            height,
        });
    }
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WEBP" {
        return None;
    }
    let le24 = |at: usize| -> Option<u32> {
        let b = bytes.get(at..at + 3)?;
        Some(u32::from(b[0]) | (u32::from(b[1]) << 8) | (u32::from(b[2]) << 16))
    };
    let le16 = |at: usize| -> Option<u32> {
        let b = bytes.get(at..at + 2)?;
        Some(u32::from(b[0]) | (u32::from(b[1]) << 8))
    };
    let (width, height) = match bytes.get(12..16)? {
        b"VP8X" => (le24(24)? + 1, le24(27)? + 1),
        b"VP8L" if *bytes.get(20)? == 0x2f => {
            let bits = u32::from_le_bytes(bytes.get(21..25)?.try_into().ok()?);
            ((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1)
        }
        b"VP8 " if bytes.get(23..26)? == [0x9d, 0x01, 0x2a] => {
            (le16(26)? & 0x3fff, le16(28)? & 0x3fff)
        }
        _ => return None,
    };
    Some(ImageHeader {
        format: ImageFormat::Webp,
        width,
        height,
    })
}

pub fn sheet_rows(width: u32, height: u32) -> Option<u32> {
    if width == 0 || height == 0 || width > MAX_SHEET_WIDTH {
        return None;
    }
    let rows = f64::from(height) * f64::from(COLUMNS) * f64::from(CELL_WIDTH)
        / (f64::from(width) * f64::from(CELL_HEIGHT));
    ROW_COUNTS
        .into_iter()
        .find(|count| (rows - f64::from(*count)).abs() < 0.02)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PetRow {
    pub row: u32,
    pub frames: u32,
    pub duration_ms: u32,
}

pub const fn pet_row(mood: PetMood) -> PetRow {
    match mood {
        PetMood::Idle => PetRow { row: 0, frames: 6, duration_ms: 1100 },
        PetMood::Running => PetRow { row: 7, frames: 6, duration_ms: 820 },
        PetMood::Waiting => PetRow { row: 6, frames: 6, duration_ms: 1010 },
        PetMood::Failed => PetRow { row: 5, frames: 8, duration_ms: 1220 },
        PetMood::Done => PetRow { row: 3, frames: 4, duration_ms: 700 },
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpriteLayout {
    pub row_shift_pct: f64,
    pub loop_shift_pct: f64,
    pub frames: u32,
    pub duration_ms: u32,
}

pub fn sprite_layout(mood: PetMood, rows: u32) -> SpriteLayout {
    let spec = pet_row(mood);
    let denom = rows.max(1);
    SpriteLayout {
        row_shift_pct: -(f64::from(spec.row) / f64::from(denom)) * 100.0,
        loop_shift_pct: -(f64::from(spec.frames) / f64::from(COLUMNS)) * 100.0,
        frames: spec.frames,
        duration_ms: spec.duration_ms,
    }
}

pub fn frame_rect(width: u32, height: u32, rows: u32, mood: PetMood, frame: u32) -> Option<Rect> {
    if rows == 0 {
        return None;
    }
    let spec = pet_row(mood);
    if spec.row >= rows || spec.frames == 0 {
        return None;
    }
    let cell_w = width / COLUMNS;
    let cell_h = height / rows;
    if cell_w == 0 || cell_h == 0 {
        return None;
    }
    let col = frame % spec.frames;
    Some(Rect {
        x: (col * cell_w) as i32,
        y: (spec.row * cell_h) as i32,
        width: cell_w,
        height: cell_h,
    })
}
