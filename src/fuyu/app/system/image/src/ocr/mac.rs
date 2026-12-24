use app_system_base::{Error, Result};
use image::RgbaImage;
use objc2::{AllocAnyThread, msg_send, rc::Retained, rc::autoreleasepool};
use objc2_core_foundation::{CFData, CFRetained, CGRect};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
};
use objc2_foundation::{NSArray, NSDictionary, NSError, NSRange, NSString};
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRecognizedText, VNRecognizedTextObservation,
    VNRectangleObservation, VNRequest, VNRequestTextRecognitionLevel,
};

use super::{Reading, Word};

const MAX_SIDE: u32 = 16_384;
const LANGUAGES: [&str; 4] = ["zh-Hans", "zh-Hant", "en-US", "ja-JP"];

struct Line {
    text: Retained<VNRecognizedText>,
    string: String,
    bounds: CGRect,
}

fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{303F}' | '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}' | '\u{FF00}'..='\u{FFEF}')
}

fn word_spans(line: &str) -> Vec<(String, usize, usize)> {
    let mut spans: Vec<(String, usize, usize)> = Vec::new();
    let mut open = false;
    let mut at = 0;
    for c in line.chars() {
        let width = c.len_utf16();
        if c.is_whitespace() {
            open = false;
        } else if is_cjk(c) {
            spans.push((c.to_string(), at, width));
            open = false;
        } else if let Some(last) = spans.last_mut().filter(|_| open) {
            last.0.push(c);
            last.2 += width;
        } else {
            spans.push((c.to_string(), at, width));
            open = true;
        }
        at += width;
    }
    spans
}

fn to_pixels(text: String, rect: CGRect, (width, height): (f64, f64)) -> Word {
    Word {
        text,
        x: (rect.origin.x * width) as f32,
        y: ((1.0 - rect.origin.y - rect.size.height) * height) as f32,
        width: (rect.size.width * width) as f32,
        height: (rect.size.height * height) as f32,
    }
}

fn word_box(text: &VNRecognizedText, start: usize, length: usize) -> Option<CGRect> {
    let range = NSRange::new(start, length);
    let result: std::result::Result<Retained<VNRectangleObservation>, Retained<NSError>> =
        unsafe { msg_send![text, boundingBoxForRange: range, error: _] };
    result
        .ok()
        .map(|observation| unsafe { observation.boundingBox() })
}

fn to_image(picture: &RgbaImage) -> Option<CFRetained<CGImage>> {
    let data = CFData::from_bytes(picture.as_raw());
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let space = CGColorSpace::new_device_rgb()?;
    let width = picture.width() as usize;
    unsafe {
        CGImage::new(
            width,
            picture.height() as usize,
            8,
            32,
            width * 4,
            Some(&space),
            CGBitmapInfo(CGImageAlphaInfo::NoneSkipLast.0),
            Some(&provider),
            std::ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

fn lines(picture: &RgbaImage) -> Result<Vec<Line>> {
    let image =
        to_image(picture).ok_or_else(|| Error::failed("the picture could not be handed over"))?;
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    request.setUsesLanguageCorrection(true);
    let languages: Vec<Retained<NSString>> = LANGUAGES
        .iter()
        .map(|language| NSString::from_str(language))
        .collect();
    request.setRecognitionLanguages(&NSArray::from_retained_slice(&languages));
    let handler = unsafe {
        VNImageRequestHandler::initWithCGImage_options(
            VNImageRequestHandler::alloc(),
            &image,
            &NSDictionary::new(),
        )
    };
    let requests: Retained<NSArray<VNRequest>> = NSArray::from_slice(&[&**request]);
    handler
        .performRequests_error(&requests)
        .map_err(|error| Error::failed(format!("the text could not be read: {error}")))?;
    let Some(observations): Option<Retained<NSArray<VNRecognizedTextObservation>>> =
        request.results()
    else {
        return Ok(Vec::new());
    };
    let mut lines: Vec<Line> = observations
        .iter()
        .filter_map(|observation| {
            let text = observation.topCandidates(1).firstObject()?;
            let string = text.string().to_string();
            Some(Line {
                text,
                string,
                bounds: unsafe { observation.boundingBox() },
            })
        })
        .collect();
    lines.sort_by(|a, b| {
        let top = |line: &Line| -(line.bounds.origin.y + line.bounds.size.height);
        top(a)
            .total_cmp(&top(b))
            .then(a.bounds.origin.x.total_cmp(&b.bounds.origin.x))
    });
    Ok(lines)
}

pub(crate) fn read(picture: &RgbaImage) -> Result<Reading> {
    let (width, height) = picture.dimensions();
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(Error::invalid(format!(
            "text is read from pictures of at most {MAX_SIDE} pixels a side"
        )));
    }
    let size = (f64::from(width), f64::from(height));
    autoreleasepool(|_| {
        let found = lines(picture)?
            .into_iter()
            .map(|line| {
                word_spans(&line.string)
                    .into_iter()
                    .map(|(text, start, length)| {
                        let rect = word_box(&line.text, start, length).unwrap_or(line.bounds);
                        to_pixels(text, rect, size)
                    })
                    .filter(|word| word.width > 0.0 && word.height > 0.0)
                    .collect::<Vec<_>>()
            })
            .filter(|words| !words.is_empty())
            .collect();
        Ok(Reading {
            lines: found,
            latin_missing: false,
        })
    })
}
