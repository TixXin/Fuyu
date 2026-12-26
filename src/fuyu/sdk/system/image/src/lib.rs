//! Contracts of the picture capabilities: `image/v1` and `ocr/v1`. Pictures stay in the main
//! program or in files; a plugin names them by path, blob id or a short run of bytes.

pub mod image;
pub mod ocr;

pub use fuyu_system_base::{Bytes, Code, Error};
use serde::{Deserialize, Serialize};

/// The most bytes a picture may decode to, four for every pixel. A bigger one is refused, and so
/// is any step that would make one.
pub const MAX_DECODED: u64 = 128 * 1024 * 1024;

/// Where a picture comes from: `{"path": "..."}`, `{"blob": 7}` or `{"bytes": "<base64>"}`. It
/// may be a PNG, JPEG, WebP, GIF or BMP; the content decides, not the name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// A file: relative to the plugin's data folder, or a full path.
    Path(String),
    /// A blob the main program holds for this plugin.
    Blob(u64),
    /// The encoded picture itself; only for small ones.
    Bytes(Bytes),
}

/// A rectangle in the pixels of a picture. What lies outside the picture is cut off.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Rect {
    /// The left edge.
    pub x: i32,
    /// The top edge.
    pub y: i32,
    /// The width.
    pub width: u32,
    /// The height.
    pub height: u32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self { x, y, width, height }
    }
}

fuyu_api::setters!(Rect { with_x => x: i32, with_y => y: i32 });

#[cfg(test)]
mod tests;
