use serde::{Deserialize, Serialize};

#[cfg(any(windows, test))]
pub mod merge;
#[cfg(any(windows, test))]
pub mod tiles;

const CJK: [&str; 3] = ["zh", "ja", "ko"];
const LATIN: [&str; 19] = ["en", "fr", "de", "es", "it", "pt", "nl", "sv", "da", "nb", "fi", "pl", "cs", "sk", "sl", "hr", "hu", "ro", "tr"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OcrWord {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Recognizer {
    pub tag: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Recognizers {
    pub engine: Option<String>,
    pub installed: Vec<Recognizer>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrLanguageStatus {
    pub installed: Vec<Recognizer>,
    pub latin: Option<String>,
    pub latin_missing: bool,
}

const MAX_PIXELS: u64 = 16_000_000;
const MAX_LONG_SIDE: u32 = 16_000;

pub fn readable_size(width: u32, height: u32) -> (u32, u32) {
    let by_pixels = (MAX_PIXELS as f64 / (f64::from(width) * f64::from(height)).max(1.0)).sqrt();
    let by_side = f64::from(MAX_LONG_SIDE) / f64::from(width.max(height).max(1));
    let scale = by_pixels.min(by_side);
    if scale >= 1.0 {
        return (width, height);
    }
    let scaled = |side: u32| ((f64::from(side) * scale) as u32).max(1);
    (scaled(width), scaled(height))
}

fn primary(tag: &str) -> String {
    tag.split(['-', '_']).next().unwrap_or(tag).to_ascii_lowercase()
}

pub fn reads_cjk(tag: &str) -> bool {
    CJK.contains(&primary(tag).as_str())
}

pub fn latin_recognizer<'a>(installed: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    installed
        .into_iter()
        .filter_map(|tag| LATIN.iter().position(|latin| *latin == primary(tag)).map(|rank| (rank, tag)))
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, tag)| tag)
}

pub fn status(recognizers: Recognizers) -> OcrLanguageStatus {
    let cjk = recognizers.engine.as_deref().is_some_and(reads_cjk);
    let latin = cjk.then(|| latin_recognizer(recognizers.installed.iter().map(|recognizer| recognizer.tag.as_str())).map(str::to_owned)).flatten();
    OcrLanguageStatus { latin_missing: cjk && latin.is_none(), latin, installed: recognizers.installed }
}

pub fn register(
    table: &mut crate::commands::CommandTable,
    read_recognizers: impl Fn() -> Option<Recognizers> + Send + Sync + 'static,
) -> Result<(), String> {
    table.register_typed("ocr_language_status", move |_: serde_json::Value, _| {
        Ok(read_recognizers().map(status))
    })?;
    Ok(())
}

#[cfg(test)]
mod tests;
