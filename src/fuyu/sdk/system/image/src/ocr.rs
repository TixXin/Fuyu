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
pub struct Look {
    /// The picture.
    pub source: Source,
    /// Only this part; without it all of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<Rect>,
}

/// One word, or one character in Chinese and Japanese.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    /// What it says.
    pub text: String,
    /// Where it is, in the pixels of the whole picture.
    pub bounds: Rect,
}

/// One line as it is printed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    /// The words joined: with a space between two that are not Chinese, Japanese or Korean.
    pub text: String,
    /// Around the words.
    pub bounds: Rect,
    /// From left to right.
    pub words: Vec<Word>,
}

/// Lines that belong together.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Paragraph {
    /// The lines joined into running text, a hyphenated word made whole again.
    pub text: String,
    /// Around the lines.
    pub bounds: Rect,
    /// From top to bottom.
    pub lines: Vec<Line>,
}

/// The text of a picture.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Recognized {
    /// The paragraphs, one per line of this.
    pub text: String,
    /// In reading order.
    pub paragraphs: Vec<Paragraph>,
    /// The system reads Chinese, Japanese or Korean but has no language for Latin letters, so
    /// English comes out badly until one is installed.
    pub latin_missing: bool,
}

/// One QR code.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Code {
    /// What it holds.
    pub text: String,
    /// Where it is, in the pixels of the whole picture.
    pub bounds: Rect,
}

/// The QR codes of a picture.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Codes {
    /// Empty when there are none.
    pub codes: Vec<Code>,
}

service! {
    /// Read pictures.
    pub trait Ocr as OcrV1 = "ocr/v1" {
        /// The text, laid out into paragraphs, with the place of every word.
        async fn recognize(Look) -> Recognized;
        /// The QR codes.
        async fn read_qr(Look) -> Codes;
    }
}
