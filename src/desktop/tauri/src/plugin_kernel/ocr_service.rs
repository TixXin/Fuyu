use std::{
    collections::{BTreeMap, VecDeque},
    path::Path,
    sync::{Mutex, PoisonError},
};

use base64::{engine::general_purpose, Engine as _};
use plugin_base::{host_service, ServeError};
use serde::Serialize;

use super::system_control::require_plugin_id;
use super::system_control_grants::{unix_millis, RATE_LIMIT_WINDOW_MS};

pub(crate) const OCR_RATE_LIMIT_MAX: usize = 20;
pub(crate) const MAX_INPUT_BYTES: usize = 20 * 1024 * 1024;
const MAX_IMAGE_SIDE: u32 = 16_384;
const MAX_IMAGE_PIXELS: u64 = 64_000_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct OcrBlock {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct OcrRecognizeResult {
    pub text: String,
    pub blocks: Vec<OcrBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct OcrQrCode {
    pub text: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct OcrQrResult {
    pub texts: Vec<String>,
    pub codes: Vec<OcrQrCode>,
}

#[derive(Debug, Default)]
pub(crate) struct OcrRates {
    calls: BTreeMap<String, VecDeque<i64>>,
}

impl OcrRates {
    pub(crate) const fn new() -> Self {
        Self { calls: BTreeMap::new() }
    }

    pub(crate) fn allow(&mut self, plugin_id: &str, now_ms: i64) -> bool {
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

static RATES: Mutex<OcrRates> = Mutex::new(OcrRates::new());

fn check_rate(plugin_id: &str) -> Result<(), ServeError> {
    let mut rates = RATES.lock().unwrap_or_else(PoisonError::into_inner);
    if !rates.allow(plugin_id, unix_millis()) {
        return Err(ServeError::new("rate-limited", "Too many OCR requests from this plugin in a short period."));
    }
    Ok(())
}

pub(crate) fn decode_data_url(data_url: &str, method: &str) -> Result<Vec<u8>, ServeError> {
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

pub(crate) fn load_image_rgba(image_data_url: Option<String>, path: Option<String>, restricted: bool, method: &str) -> Result<(u32, u32, Vec<u8>), ServeError> {
    let bytes = match (image_data_url, path) {
        (Some(url), None) if !url.is_empty() => decode_data_url(&url, method)?,
        (None, Some(file_path)) if !file_path.trim().is_empty() => {
            if restricted {
                return Err(ServeError::new("forbidden", "A restricted plugin cannot run OCR on local file paths; pass imageDataUrl instead."));
            }
            let path = Path::new(file_path.trim());
            let meta = std::fs::metadata(path).map_err(|_| ServeError::new("not-found", "The image file does not exist."))?;
            if !meta.is_file() {
                return Err(ServeError::bad_params(method, "path must point to a regular image file"));
            }
            if meta.len() > MAX_INPUT_BYTES as u64 {
                return Err(ServeError::new("too-large", format!("Image file is {} bytes, over the {MAX_INPUT_BYTES} byte limit.", meta.len())));
            }
            std::fs::read(path).map_err(|error| ServeError::new("failed", format!("Failed to read image file: {error}")))?
        }
        _ => return Err(ServeError::bad_params(method, "provide either imageDataUrl or path (not both)")),
    };
    let decoded = image::load_from_memory(&bytes)
        .map_err(|error| ServeError::bad_params(method, format!("Could not decode image: {error}")))?;
    let (width, height) = (decoded.width(), decoded.height());
    if width == 0 || height == 0 || width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return Err(ServeError::new("too-large", "Image dimensions exceed OCR limits."));
    }
    Ok((width, height, decoded.to_rgba8().into_raw()))
}

#[host_service("ocr.recognize", timeout_ms = 20_000)]
async fn host_recognize(plugin_id: String, restricted: Option<bool>, image_data_url: Option<String>, path: Option<String>) -> Result<OcrRecognizeResult, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    check_rate(plugin_id)?;
    let restricted = restricted.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        let (width, height, rgba) = load_image_rgba(image_data_url, path, restricted, "ocr.recognize")?;
        let lines = crate::platform::ocr::recognize_words(width, height, &rgba).unwrap_or_default();
        let text = crate::screenshot::ocr_layout::lay_out(&lines);
        let blocks = lines
            .into_iter()
            .flatten()
            .map(|word| OcrBlock { text: word.text, x: word.x, y: word.y, width: word.width, height: word.height })
            .collect();
        Ok(OcrRecognizeResult { text, blocks })
    })
    .await
    .map_err(|error| ServeError::new("failed", format!("OCR task failed: {error}")))?
}

#[host_service("ocr.readQr", timeout_ms = 15_000)]
async fn host_read_qr(plugin_id: String, restricted: Option<bool>, image_data_url: Option<String>, path: Option<String>) -> Result<OcrQrResult, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    check_rate(plugin_id)?;
    let restricted = restricted.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        let (width, height, rgba) = load_image_rgba(image_data_url, path, restricted, "ocr.readQr")?;
        let raw = crate::screenshot::qr::read_codes(width, height, &rgba);
        let texts = raw.iter().map(|code| code.text.clone()).collect();
        let codes = raw
            .into_iter()
            .map(|code| OcrQrCode { text: code.text, x: code.x, y: code.y, width: code.width, height: code.height })
            .collect();
        Ok(OcrQrResult { texts, codes })
    })
    .await
    .map_err(|error| ServeError::new("failed", format!("QR task failed: {error}")))?
}

#[cfg(test)]
mod tests {
    use base64::{engine::general_purpose, Engine as _};

    use super::{decode_data_url, load_image_rgba, OcrRates, OCR_RATE_LIMIT_MAX};

    #[test]
    fn ocr_validates_inputs_restricted_paths_and_reads_qr() {
        assert_eq!(decode_data_url("https://example.com/a.png", "ocr.readQr").err().map(|e| e.code).as_deref(), Some("bad-params"));
        assert_eq!(decode_data_url("data:image/svg+xml;base64,AA==", "ocr.readQr").err().map(|e| e.code).as_deref(), Some("bad-params"));
        assert_eq!(load_image_rgba(None, None, false, "ocr.recognize").err().map(|e| e.code).as_deref(), Some("bad-params"));
        assert_eq!(load_image_rgba(Some("data:image/png;base64,AA==".into()), Some("/tmp/a.png".into()), false, "ocr.recognize").err().map(|e| e.code).as_deref(), Some("bad-params"));
        assert_eq!(load_image_rgba(None, Some("/tmp/a.png".into()), true, "ocr.recognize").err().map(|e| e.code).as_deref(), Some("forbidden"));

        let sample = include_bytes!("../screenshot/qr_samples/url.png");
        let url = format!("data:image/png;base64,{}", general_purpose::STANDARD.encode(sample));
        let (w, h, rgba) = load_image_rgba(Some(url), None, true, "ocr.readQr").expect("decoded");
        let codes = crate::screenshot::qr::read_codes(w, h, &rgba);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].text, "https://github.com/TixXin/fuyu");
    }

    #[test]
    fn ocr_rate_limiter_and_registration_work() {
        let mut rates = OcrRates::new();
        for step in 0..OCR_RATE_LIMIT_MAX {
            assert!(rates.allow("@a/ocr", 1000 + step as i64));
        }
        assert!(!rates.allow("@a/ocr", 2000));
        let serve = plugin_base::Serve::registered().unwrap_or_default();
        let names = serve.names();
        for method in ["ocr.recognize", "ocr.readQr"] {
            assert!(names.contains(&method), "{method} is not registered");
        }
    }
}
