//! `ocr/v1`: read the text and the QR codes in a picture, on this computer and nowhere else.
//!
//! A system without an installed recognition language answers [`crate::Code::Unsupported`];
//! a picture without text answers an empty [`Recognized`].

mod fake;

use fuyu_api::service;
use serde::{Deserialize, Serialize};

use crate::{Rect, Source};

pub use fake::FakeOcr;

/// The service name.
pub const SERVICE: &str = "ocr/v1";

/// Which picture, and which part of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Look {
    /// The picture.
    pub source: Source,
    /// Only this part; without it all of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<Rect>,
}

impl Look {
    pub fn new(source: Source) -> Self {
        Self { source, region: None }
    }
}

fuyu_api::setters!(Look { with_region => region: Option<Rect> });

/// One word, or one character in Chinese and Japanese.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Word {
    /// What it says.
    pub text: String,
    /// Where it is, in the pixels of the whole picture.
    pub bounds: Rect,
}

impl Word {
    pub const fn new(text: String, bounds: Rect) -> Self {
        Self { text, bounds }
    }
}

/// One line as it is printed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Line {
    /// The words joined: with a space between two that are not Chinese, Japanese or Korean.
    pub text: String,
    /// Around the words.
    pub bounds: Rect,
    /// From left to right.
    pub words: Vec<Word>,
}

impl Line {
    pub const fn new(text: String, bounds: Rect, words: Vec<Word>) -> Self {
        Self { text, bounds, words }
    }
}

fuyu_api::setters!(Line { with_text => text: String, with_words => words: Vec<Word> });

/// Lines that belong together.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Paragraph {
    /// The lines joined into running text, a hyphenated word made whole again.
    pub text: String,
    /// Around the lines.
    pub bounds: Rect,
    /// From top to bottom.
    pub lines: Vec<Line>,
}

impl Paragraph {
    pub const fn new(text: String, bounds: Rect, lines: Vec<Line>) -> Self {
        Self { text, bounds, lines }
    }
}

fuyu_api::setters!(Paragraph { with_lines => lines: Vec<Line> });

/// The text of a picture.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Recognized {
    /// The paragraphs, one per line of this.
    pub text: String,
    /// In reading order.
    pub paragraphs: Vec<Paragraph>,
    /// The system reads Chinese, Japanese or Korean but has no language for Latin letters, so
    /// English comes out badly until one is installed.
    pub latin_missing: bool,
}

impl Recognized {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Recognized {
    with_text => text: String,
    with_paragraphs => paragraphs: Vec<Paragraph>,
    with_latin_missing => latin_missing: bool,
});

/// One QR code.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Code {
    /// What it holds.
    pub text: String,
    /// Where it is, in the pixels of the whole picture.
    pub bounds: Rect,
}

impl Code {
    pub const fn new(text: String, bounds: Rect) -> Self {
        Self { text, bounds }
    }
}

/// The QR codes of a picture.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Codes {
    /// Empty when there are none.
    pub codes: Vec<Code>,
}

impl Codes {
    pub const fn new(codes: Vec<Code>) -> Self {
        Self { codes }
    }
}

/// The recognition languages of this computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Languages {
    /// Language tags such as `zh-Hans-CN`. Empty means [`Ocr::recognize`] fails with
    /// `unsupported`.
    pub installed: Vec<String>,
    /// Whether the user can add more with [`Ocr::open_language_settings`].
    pub addable: bool,
}

impl Languages {
    pub const fn new(installed: Vec<String>, addable: bool) -> Self {
        Self { installed, addable }
    }
}

service! {
    /// Read pictures.
    pub trait Ocr as OcrV1 = "ocr/v1" {
        /// The text, laid out into paragraphs, with the place of every word.
        async fn recognize(Look) -> Recognized;
        /// The QR codes.
        async fn read_qr(Look) -> Codes;
        /// The installed recognition languages.
        async fn languages(()) -> Languages;
        /// Show the system's page where languages are added. Windows only; elsewhere it fails
        /// with `unsupported`, as the system brings its languages with it.
        async fn open_language_settings(()) -> ();
    }
}
