//! `image/v1`: read what a picture is, change it in one chain of steps, make thumbnails, and get
//! the icon of a file or program.

mod fake;

use fuyu_api::service;
use serde::{Deserialize, Serialize};

use crate::{Bytes, Rect, Source};

pub use fake::FakeImage;

/// The service name.
pub const SERVICE: &str = "image/v1";

/// The most steps one [`Run`] takes.
pub const MAX_STEPS: usize = 64;
/// The most pictures one [`Stitch`] adds.
pub const MAX_STITCHED: usize = 256;
/// The most layers of one shadow step.
pub const MAX_LAYERS: usize = 4;
/// The widest blur and shadow, in pixels.
pub const MAX_BLUR: u32 = 256;
/// The most bytes [`Output::Inline`] hands over; a bigger result is refused.
pub const MAX_INLINE: u64 = 256 * 1024;
/// The longest side of a thumbnail.
pub const MAX_THUMBNAIL_SIDE: u32 = 1024;
/// The longest side of an icon.
pub const MAX_ICON_SIDE: u32 = 256;

/// How a picture is stored.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Format {
    /// PNG.
    #[default]
    Png,
    /// JPEG. It has no transparency: what is clear turns white.
    Jpeg,
    /// WebP, written without loss.
    Webp,
    /// GIF; read only, its first frame.
    Gif,
    /// BMP; read only.
    Bmp,
}

/// Ask what a picture is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Probe {
    /// The picture.
    pub source: Source,
}

impl Probe {
    pub const fn new(source: Source) -> Self {
        Self { source }
    }
}

/// What a picture is, without changing it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Info {
    /// Pixels across, as it is meant to be shown (a camera's turn applied).
    pub width: u32,
    /// Pixels down.
    pub height: u32,
    /// How it is stored.
    pub format: Format,
    /// The size of the stored data.
    pub size: u64,
}

impl Info {
    pub const fn new(width: u32, height: u32, format: Format, size: u64) -> Self {
        Self { width, height, format, size }
    }
}

fuyu_api::setters!(Info { with_width => width: u32, with_height => height: u32, with_size => size: u64 });

/// Where a result goes: `"blob"`, `{"file": "..."}` or `"inline"`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Output {
    /// The main program keeps it. Release the blob when done.
    #[default]
    Blob,
    /// Write it here, replacing what was there: relative to the plugin's data folder, or a full
    /// path. The folder must exist.
    File(String),
    /// Hand the bytes over, at most [`MAX_INLINE`] of them.
    Inline,
}

/// A picture that was made.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Made {
    /// Pixels across.
    pub width: u32,
    /// Pixels down.
    pub height: u32,
    /// How it is stored.
    pub format: Format,
    /// The size of the stored data.
    pub size: u64,
    /// For [`Output::Blob`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blob: Option<u64>,
    /// For [`Output::File`]: the full path, with forward slashes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// For [`Output::Inline`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<Bytes>,
}

impl Made {
    pub fn new(width: u32, height: u32, format: Format, size: u64) -> Self {
        Self { width, height, format, size, ..Self::default() }
    }
}

fuyu_api::setters!(Made {
    with_blob => blob: Option<u64>,
    with_path => path: Option<String>,
    with_bytes => bytes: Option<Bytes>,
});

/// Read a picture, take it through `steps` in order and store the result once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Run {
    /// The picture to start with.
    pub source: Source,
    /// At most [`MAX_STEPS`]; none only converts.
    #[serde(default)]
    pub steps: Vec<Step>,
    /// How to store the result: [`Format::Png`], [`Format::Jpeg`] or [`Format::Webp`]. Without
    /// it a file output goes by its extension, and everything else is PNG.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<Format>,
    /// For JPEG, 1 to 100; 85 without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<u8>,
    /// Where the result goes.
    #[serde(default)]
    pub output: Output,
}

impl Run {
    pub fn new(source: Source) -> Self {
        Self { source, steps: Default::default(), format: None, quality: None, output: Default::default() }
    }
}

fuyu_api::setters!(Run {
    with_steps => steps: Vec<Step>,
    with_format => format: Option<Format>,
    with_quality => quality: Option<u8>,
    with_output => output: Output,
});

/// One change to the picture as the steps before left it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    /// Keep only this part.
    Crop(Rect),
    /// Change the size.
    Resize(Resize),
    /// Turn by quarters.
    Rotate(Turn),
    /// Mirror.
    Flip(Axis),
    /// Turn a part into squares of one colour each.
    Mosaic(Mosaic),
    /// Blur a part or all of it.
    Blur(Blur),
    /// Round the corners, by this radius.
    Round(u32),
    /// Add clear pixels around it.
    Padding(Padding),
    /// Draw a shadow behind what is not clear. It does not grow the picture: pad it first.
    Shadow(Vec<Layer>),
    /// Paint behind what is clear.
    Background(Fill),
    /// Join more pictures to it.
    Stitch(Stitch),
}

/// A new size. With one side given the other follows the proportions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Resize {
    /// Pixels across.
    pub width: Option<u32>,
    /// Pixels down.
    pub height: Option<u32>,
    /// With both sides given: take them exactly. Otherwise the picture keeps its proportions and
    /// fits inside them.
    pub stretch: bool,
}

impl Resize {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Resize {
    with_width => width: Option<u32>,
    with_height => height: Option<u32>,
    with_stretch => stretch: bool,
});

/// A turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Turn {
    /// A quarter clockwise.
    Right,
    /// Upside down.
    Half,
    /// A quarter counterclockwise.
    Left,
}

/// Which way to mirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Axis {
    /// Left and right change places.
    Horizontal,
    /// Top and bottom change places.
    Vertical,
}

/// Hide a part behind squares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Mosaic {
    /// What to hide.
    pub area: Rect,
    /// The side of a square, at least 2. To hide text make it as tall as the letters or taller.
    pub block: u32,
}

impl Mosaic {
    pub const fn new(area: Rect, block: u32) -> Self {
        Self { area, block }
    }
}

/// Blur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Blur {
    /// What to blur; without it the whole picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<Rect>,
    /// How far, 1 to [`MAX_BLUR`] pixels.
    pub radius: u32,
}

impl Blur {
    pub fn new(radius: u32) -> Self {
        Self { radius, area: None }
    }
}

fuyu_api::setters!(Blur { with_area => area: Option<Rect> });

/// Clear pixels to add on each side.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Padding {
    /// On the left.
    pub left: u32,
    /// On top.
    pub top: u32,
    /// On the right.
    pub right: u32,
    /// Below.
    pub bottom: u32,
    /// Then grow the shorter side until width to height is this, keeping the content centred.
    /// Ignored if that would pass [`crate::MAX_DECODED`].
    pub ratio: Option<(u32, u32)>,
}

impl Padding {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Padding {
    with_left => left: u32,
    with_top => top: u32,
    with_right => right: u32,
    with_bottom => bottom: u32,
    with_ratio => ratio: Option<(u32, u32)>,
});

/// One black shadow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Layer {
    /// How soft, 0 to [`MAX_BLUR`] pixels.
    pub blur: u32,
    /// Moved right by this much.
    pub x: i32,
    /// Moved down by this much.
    pub y: i32,
    /// From 0 to 1.
    pub opacity: f32,
}

impl Layer {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Layer { with_blur => blur: u32, with_x => x: i32, with_y => y: i32, with_opacity => opacity: f32 });

/// A colour; `a` is how solid, 255 when left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Color {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// How solid.
    #[serde(default = "solid")]
    pub a: u8,
}

impl Color {
    pub fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: solid() }
    }
}

fuyu_api::setters!(Color { with_a => a: u8 });

fn solid() -> u8 {
    255
}

impl Color {
    /// A solid colour.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
}

/// What to paint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fill {
    /// One colour.
    Color(Color),
    /// From the top left corner to the bottom right one.
    Gradient {
        /// At the top left.
        from: Color,
        /// At the bottom right.
        to: Color,
    },
}

/// Which way to join pictures.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    /// Each below the one before.
    #[default]
    Down,
    /// Each to the right of the one before.
    Right,
}

/// Join pictures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Stitch {
    /// The pictures after this one, in order, at most [`MAX_STITCHED`].
    pub with: Vec<Source>,
    /// Which way.
    #[serde(default)]
    pub direction: Direction,
    /// The pictures are successive views of something being scrolled that way, all the same
    /// size. What two of them show is kept once, and so is a header or footer that never moves.
    /// A view that does not follow on is an [`crate::Code::NotFound`] failure.
    #[serde(default)]
    pub overlap: bool,
}

impl Stitch {
    pub fn new(with: Vec<Source>) -> Self {
        Self { with, direction: Default::default(), overlap: Default::default() }
    }
}

fuyu_api::setters!(Stitch { with_direction => direction: Direction, with_overlap => overlap: bool });

/// A small picture of a picture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Thumbnail {
    /// The picture.
    pub source: Source,
    /// The longest side, 1 to [`MAX_THUMBNAIL_SIDE`]; a smaller picture is not enlarged.
    pub side: u32,
    /// Where the PNG goes.
    #[serde(default)]
    pub output: Output,
}

impl Thumbnail {
    pub fn new(source: Source, side: u32) -> Self {
        Self { source, side, output: Default::default() }
    }
}

fuyu_api::setters!(Thumbnail { with_output => output: Output });

/// The icon the system shows for a file, folder or program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct IconOf {
    /// A full path, or one relative to the plugin's data folder. On Windows an installed app
    /// may also be named as `shell:AppsFolder\<app id>`.
    pub path: String,
    /// The side wanted, 1 to [`MAX_ICON_SIDE`].
    pub side: u32,
    /// Where the PNG goes.
    #[serde(default)]
    pub output: Output,
}

impl IconOf {
    pub fn new(path: String, side: u32) -> Self {
        Self { path, side, output: Default::default() }
    }
}

fuyu_api::setters!(IconOf { with_output => output: Output });

service! {
    /// Read, change and store pictures.
    pub trait Image as ImageV1 = "image/v1" {
        /// What a picture is.
        async fn info(Probe) -> Info;
        /// Take a picture through a chain of steps and store the result.
        async fn run(Run) -> Made;
        /// A small PNG of a picture.
        async fn thumbnail(Thumbnail) -> Made;
        /// The icon of a file or program, as a PNG.
        async fn icon_of(IconOf) -> Made;
    }
}
