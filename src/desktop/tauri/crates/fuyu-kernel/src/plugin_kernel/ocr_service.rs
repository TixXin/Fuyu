use std::collections::{BTreeMap, VecDeque};

use base64::{engine::general_purpose, Engine as _};
use plugin_base::ServeError;
use serde::Serialize;

use super::system_control_grants::RATE_LIMIT_WINDOW_MS;

pub const OCR_RATE_LIMIT_MAX: usize = 20;
pub const MAX_INPUT_BYTES: usize = 20 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OcrBlock {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OcrRecognizeResult {
    pub text: String,
    pub blocks: Vec<OcrBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OcrQrCode {
    pub text: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OcrQrResult {
    pub texts: Vec<String>,
    pub codes: Vec<OcrQrCode>,
}

#[derive(Debug, Default)]
pub struct OcrRates {
    calls: BTreeMap<String, VecDeque<i64>>,
}

impl OcrRates {
    pub const fn new() -> Self {
        Self { calls: BTreeMap::new() }
    }

    pub fn allow(&mut self, plugin_id: &str, now_ms: i64) -> bool {
        let cutoff = now_ms.saturating_sub(RATE_LIMIT_WINDOW_MS);
        let window = self.calls.entry(plugin_id.to_owned()).or_default();
        while window.front().is_some_and(|at| *at < cutoff) {
            window.pop_front();
        }
        if window.len() >= OCR_RATE_LIMIT_MAX {
            return false;
        }
        window.push_back(now_ms);
        true
    }
}

pub fn decode_data_url(data_url: &str, method: &str) -> Result<Vec<u8>, ServeError> {
    let Some((header, body)) = data_url.split_once(";base64,") else {
        return Err(ServeError::bad_params(method, "imageDataUrl must be a base64 data:image/* URL"));
    };
    let lower = header.to_ascii_lowercase();
    if !matches!(lower.as_str(), "data:image/png" | "data:image/jpeg" | "data:image/jpg" | "data:image/webp" | "data:image/bmp") {
        return Err(ServeError::bad_params(method, "imageDataUrl must be PNG, JPEG, WebP or BMP"));
    }
    if body.len() > MAX_INPUT_BYTES * 2 {
        return Err(ServeError::new("too-large", format!("imageDataUrl exceeds the {MAX_INPUT_BYTES} byte limit.")));
    }
    let bytes = general_purpose::STANDARD
        .decode(body.trim())
        .map_err(|_| ServeError::bad_params(method, "imageDataUrl contains invalid base64"))?;
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(ServeError::new("too-large", format!("Image data is {} bytes, over the {MAX_INPUT_BYTES} byte limit.", bytes.len())));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::{decode_data_url, OcrRates, OCR_RATE_LIMIT_MAX};

    #[test]
    fn ocr_data_url_and_rate_limiter_enforce_limits() {
        assert_eq!(decode_data_url("https://example.com/a.png", "ocr.readQr").err().map(|e| e.code).as_deref(), Some("bad-params"));
        assert_eq!(decode_data_url("data:image/svg+xml;base64,AA==", "ocr.readQr").err().map(|e| e.code).as_deref(), Some("bad-params"));
        let mut rates = OcrRates::new();
        for step in 0..OCR_RATE_LIMIT_MAX {
            assert!(rates.allow("@a/ocr", 1000 + step as i64));
        }
        assert!(!rates.allow("@a/ocr", 2000));
    }
}
