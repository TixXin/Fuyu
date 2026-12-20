use std::io::Cursor;
use std::sync::{Condvar, Mutex, PoisonError};

use base64::{engine::general_purpose, Engine as _};
use image::{imageops::FilterType, ImageFormat, ImageReader, Limits, RgbaImage};
use plugin_base::ServeError;
use serde::Serialize;

use super::edit_image::image_hash;
use super::plugin_view::MAX_IMAGE_BYTES;

pub const MAX_COPY_IMAGE_BYTES: usize = MAX_IMAGE_BYTES as usize;
pub const MAX_COPY_IMAGE_SIDE: u32 = 4096;
pub const MAX_DECODE_SIDE: u32 = 16_384;
pub const MAX_DECODE_PIXELS: u64 = 64_000_000;
pub const MAX_DECODE_ALLOC_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_CONCURRENT_IMAGE_DECODES: usize = 2;
pub const MAX_ID_LEN: usize = 128;

struct DecodeLimiter {
    active: Mutex<usize>,
    ready: Condvar,
    limit: usize,
}

struct DecodePermit<'a> {
    limiter: &'a DecodeLimiter,
}

impl Drop for DecodePermit<'_> {
    fn drop(&mut self) {
        let mut active = self.limiter.active.lock().unwrap_or_else(PoisonError::into_inner);
        *active = active.saturating_sub(1);
        self.limiter.ready.notify_one();
    }
}

impl DecodeLimiter {
    const fn new(limit: usize) -> Self {
        Self { active: Mutex::new(0), ready: Condvar::new(), limit }
    }

    fn acquire(&self) -> DecodePermit<'_> {
        let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        while *active >= self.limit {
            active = self.ready.wait(active).unwrap_or_else(PoisonError::into_inner);
        }
        *active += 1;
        DecodePermit { limiter: self }
    }
}

static DECODE_LIMITER: DecodeLimiter = DecodeLimiter::new(MAX_CONCURRENT_IMAGE_DECODES);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ClipboardCopiedImage {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub id: Option<String>,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ClipboardFavoriteResult {
    pub ok: bool,
    pub id: String,
    pub favorite: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ClipboardRemoved {
    pub ok: bool,
    pub id: String,
}

pub struct DecodedCopyImage {
    pub width: u32,
    pub height: u32,
    pub rgba: RgbaImage,
    pub hash: String,
}

pub fn entry_id_of<'a>(method: &str, id: &'a str) -> Result<&'a str, ServeError> {
    if id.is_empty() || id.trim().is_empty() || id.len() > MAX_ID_LEN {
        return Err(ServeError::bad_params(method, format!("id must be a non-empty string up to {MAX_ID_LEN} bytes")));
    }
    Ok(id)
}

fn expected_format(mime: &str) -> Result<ImageFormat, ServeError> {
    match mime {
        "image/png" => Ok(ImageFormat::Png),
        "image/jpeg" => Ok(ImageFormat::Jpeg),
        _ => Err(ServeError::bad_params("clipboard.copyImage", "mime must be \"image/png\" or \"image/jpeg\"")),
    }
}

fn decode_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DECODE_SIDE);
    limits.max_image_height = Some(MAX_DECODE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_ALLOC_BYTES);
    limits
}

pub fn decode_copy_image(data: &str, mime: &str) -> Result<DecodedCopyImage, ServeError> {
    let expected = expected_format(mime)?;
    if data.is_empty() {
        return Err(ServeError::bad_params("clipboard.copyImage", "data must be a non-empty base64 string"));
    }
    let max_b64_len = MAX_COPY_IMAGE_BYTES.div_ceil(3).saturating_mul(4).saturating_add(4);
    if data.len() > max_b64_len {
        return Err(ServeError::new("too-large", format!("The image exceeds the {MAX_COPY_IMAGE_BYTES} byte limit.")));
    }
    let _permit = DECODE_LIMITER.acquire();
    let bytes = general_purpose::STANDARD
        .decode(data)
        .map_err(|_| ServeError::bad_params("clipboard.copyImage", "data must be valid base64"))?;
    if bytes.is_empty() {
        return Err(ServeError::bad_params("clipboard.copyImage", "image data cannot be empty"));
    }
    if bytes.len() > MAX_COPY_IMAGE_BYTES {
        return Err(ServeError::new(
            "too-large",
            format!("The image is {} bytes, over the {MAX_COPY_IMAGE_BYTES} byte limit.", bytes.len()),
        ));
    }

    let mut probe = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|_| ServeError::bad_params("clipboard.copyImage", "could not inspect image format"))?;
    if probe.format() != Some(expected) {
        return Err(ServeError::bad_params("clipboard.copyImage", "image bytes do not match declared mime"));
    }
    probe.limits(decode_limits());
    let (raw_w, raw_h) = probe
        .into_dimensions()
        .map_err(|_| ServeError::bad_params("clipboard.copyImage", "could not read image dimensions"))?;
    let pixels = u64::from(raw_w).saturating_mul(u64::from(raw_h));
    if raw_w == 0 || raw_h == 0 || raw_w > MAX_DECODE_SIDE || raw_h > MAX_DECODE_SIDE || pixels > MAX_DECODE_PIXELS {
        return Err(ServeError::bad_params(
            "clipboard.copyImage",
            format!("image dimensions {raw_w}x{raw_h} exceed the decode limit"),
        ));
    }

    let mut reader = ImageReader::with_format(Cursor::new(&bytes), expected);
    reader.limits(decode_limits());
    let decoded = reader
        .decode()
        .map_err(|_| ServeError::bad_params("clipboard.copyImage", "could not decode image data"))?;
    let resized = if decoded.width() > MAX_COPY_IMAGE_SIDE || decoded.height() > MAX_COPY_IMAGE_SIDE {
        decoded.resize(MAX_COPY_IMAGE_SIDE, MAX_COPY_IMAGE_SIDE, FilterType::Triangle)
    } else {
        decoded
    };
    let rgba = resized.into_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 || width > MAX_COPY_IMAGE_SIDE || height > MAX_COPY_IMAGE_SIDE {
        return Err(ServeError::bad_params("clipboard.copyImage", "decoded image dimensions are invalid"));
    }
    let hash = image_hash(width as usize, height as usize, rgba.as_raw());
    Ok(DecodedCopyImage { width, height, rgba, hash })
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use base64::{engine::general_purpose, Engine as _};
    use image::{DynamicImage, ImageFormat, RgbImage, Rgba, RgbaImage};

    use super::{
        decode_copy_image, entry_id_of, DecodeLimiter, DECODE_LIMITER, MAX_CONCURRENT_IMAGE_DECODES,
        MAX_COPY_IMAGE_BYTES, MAX_COPY_IMAGE_SIDE, MAX_ID_LEN,
    };

    fn png_b64(width: u32, height: u32) -> String {
        let img = RgbaImage::from_pixel(width, height, Rgba([10, 120, 220, 255]));
        let mut out = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(img).write_to(&mut out, ImageFormat::Png).expect("encode png");
        general_purpose::STANDARD.encode(out.into_inner())
    }

    fn jpeg_b64(width: u32, height: u32) -> String {
        let img = RgbImage::from_pixel(width, height, image::Rgb([200, 90, 30]));
        let mut out = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(img).write_to(&mut out, ImageFormat::Jpeg).expect("encode jpeg");
        general_purpose::STANDARD.encode(out.into_inner())
    }

    #[test]
    fn decodes_png_and_jpeg_and_downscales_oversized_sides_proportionally() {
        let png = decode_copy_image(&png_b64(80, 40), "image/png").expect("png");
        assert_eq!((png.width, png.height), (80, 40));
        assert!(!png.hash.is_empty());

        let jpg = decode_copy_image(&jpeg_b64(64, 32), "image/jpeg").expect("jpeg");
        assert_eq!((jpg.width, jpg.height), (64, 32));

        let wide = decode_copy_image(&png_b64(5000, 2500), "image/png").expect("wide png");
        assert_eq!((wide.width, wide.height), (MAX_COPY_IMAGE_SIDE, 2048));

        let tall = decode_copy_image(&png_b64(1000, 5000), "image/png").expect("tall png");
        assert_eq!(tall.height, MAX_COPY_IMAGE_SIDE);
        assert!(tall.width > 0 && tall.width < 1000);
    }

    #[test]
    fn rejects_untrusted_spoofed_corrupt_oversized_and_bomb_images() {
        assert_eq!(decode_copy_image("", "image/png").err().map(|e| e.code).as_deref(), Some("bad-params"));
        assert_eq!(decode_copy_image("not!base64", "image/png").err().map(|e| e.code).as_deref(), Some("bad-params"));
        assert_eq!(decode_copy_image(&png_b64(8, 8), "image/webp").err().map(|e| e.code).as_deref(), Some("bad-params"));
        assert_eq!(decode_copy_image(&png_b64(8, 8), "image/jpeg").err().map(|e| e.code).as_deref(), Some("bad-params"));
        assert_eq!(decode_copy_image(&jpeg_b64(8, 8), "image/png").err().map(|e| e.code).as_deref(), Some("bad-params"));

        let svg = general_purpose::STANDARD.encode(b"<svg><script>alert(1)</script></svg>");
        assert_eq!(decode_copy_image(&svg, "image/png").err().map(|e| e.code).as_deref(), Some("bad-params"));

        let truncated_png = general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x10\x00\x00\x00\x10\x08\x06\x00\x00\x00");
        assert_eq!(decode_copy_image(&truncated_png, "image/png").err().map(|e| e.code).as_deref(), Some("bad-params"));

        let header_bomb = [
            b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR".as_slice(),
            &20_000u32.to_be_bytes(),
            &20_000u32.to_be_bytes(),
            &[8, 6, 0, 0, 0, 0, 0, 0, 0],
        ]
        .concat();
        assert_eq!(
            decode_copy_image(&general_purpose::STANDARD.encode(header_bomb), "image/png").err().map(|e| e.code).as_deref(),
            Some("bad-params")
        );

        let too_big = "A".repeat(MAX_COPY_IMAGE_BYTES.div_ceil(3) * 4 + 8);
        assert_eq!(decode_copy_image(&too_big, "image/png").err().map(|e| e.code).as_deref(), Some("too-large"));

        assert_eq!(entry_id_of("clipboard.remove", "").err().map(|e| e.code).as_deref(), Some("bad-params"));
        assert_eq!(entry_id_of("clipboard.remove", "   ").err().map(|e| e.code).as_deref(), Some("bad-params"));
        assert_eq!(entry_id_of("clipboard.remove", &"a".repeat(MAX_ID_LEN + 1)).err().map(|e| e.code).as_deref(), Some("bad-params"));
        assert_eq!(entry_id_of("clipboard.remove", "item-1").ok(), Some("item-1"));
    }

    #[test]
    fn limits_concurrent_image_decodes_globally_and_releases_permits_on_panic() {
        use std::sync::{
            atomic::{AtomicBool, AtomicUsize, Ordering},
            Arc, Barrier,
        };
        use std::thread;
        use std::time::Duration;

        assert!((1..=2).contains(&MAX_CONCURRENT_IMAGE_DECODES));

        let limiter = Arc::new(DecodeLimiter::new(MAX_CONCURRENT_IMAGE_DECODES));
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let start = Arc::new(Barrier::new(6));
        let handles: Vec<_> = (0..6)
            .map(|i| {
                let lim = Arc::clone(&limiter);
                let act = Arc::clone(&active);
                let pk = Arc::clone(&peak);
                let bar = Arc::clone(&start);
                thread::spawn(move || {
                    bar.wait();
                    let _permit = lim.acquire();
                    let now = act.fetch_add(1, Ordering::SeqCst) + 1;
                    pk.fetch_max(now, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(25));
                    act.fetch_sub(1, Ordering::SeqCst);
                    if i == 0 {
                        panic!("simulated decode panic");
                    }
                })
            })
            .collect();
        for (i, handle) in handles.into_iter().enumerate() {
            if i == 0 {
                assert!(handle.join().is_err());
            } else {
                handle.join().unwrap();
            }
        }
        assert_eq!(active.load(Ordering::SeqCst), 0);
        assert!(peak.load(Ordering::SeqCst) <= MAX_CONCURRENT_IMAGE_DECODES);

        let permits: Vec<_> = (0..MAX_CONCURRENT_IMAGE_DECODES).map(|_| DECODE_LIMITER.acquire()).collect();
        assert_eq!(decode_copy_image("", "image/png").err().map(|e| e.code).as_deref(), Some("bad-params"));
        let png = png_b64(16, 16);
        let finished = Arc::new(AtomicBool::new(false));
        let done_flag = Arc::clone(&finished);
        let worker = thread::spawn(move || {
            let decoded = decode_copy_image(&png, "image/png").expect("decode after permit release");
            done_flag.store(true, Ordering::SeqCst);
            decoded
        });
        thread::sleep(Duration::from_millis(80));
        assert!(!finished.load(Ordering::SeqCst), "decode_copy_image ran while all decode permits were held");
        drop(permits);
        let decoded = worker.join().unwrap();
        assert_eq!((decoded.width, decoded.height), (16, 16));
    }
}
