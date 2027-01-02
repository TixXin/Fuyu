use app_system_base::{Error, Result};
use fuyu_system_image::ocr::Languages;
use image::{RgbaImage, imageops};
use objc2::{AllocAnyThread, rc::Retained, rc::autoreleasepool};
use objc2_core_foundation::{CFData, CFRetained, CGRect};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
};
use objc2_foundation::{NSArray, NSDictionary, NSRange, NSString};
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRecognizedText, VNRecognizedTextObservation,
    VNRequest, VNRequestTextRecognitionLevel,
};

use super::{ReadLine, Reading, Word, tiles::read_in_tiles};

const MIN_SIDE: u32 = 3;
const MAX_SIDE: u32 = 16_384;
const TILE_MAX: u32 = 2_048;
const LANGUAGES: [&str; 5] = ["zh-Hans", "zh-Hant", "en-US", "ja-JP", "ko-KR"];

struct Line {
    text: Retained<VNRecognizedText>,
    string: String,
    bounds: CGRect,
}

fn word_spans(line: &str) -> Vec<(String, usize, usize)> {
    let mut spans: Vec<(String, usize, usize)> = Vec::new();
    let mut open = false;
    let mut at = 0;
    for c in line.chars() {
        let width = c.len_utf16();
        if c.is_whitespace() {
            open = false;
        } else if super::is_cjk_wide(c) {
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
    let observation = unsafe { text.boundingBoxForRange_error(range) }.ok()?;
    Some(unsafe { observation.boundingBox() })
}

fn on_white(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len());
    for pixel in rgba.as_chunks::<4>().0 {
        let alpha = u32::from(pixel[3]);
        let rest = 255 - alpha;
        let blend = |channel: u8| ((u32::from(channel) * alpha + 255 * rest + 127) / 255) as u8;
        out.extend_from_slice(&[blend(pixel[0]), blend(pixel[1]), blend(pixel[2]), 255]);
    }
    out
}

fn to_image(picture: &RgbaImage) -> Option<CFRetained<CGImage>> {
    let flat = on_white(picture.as_raw());
    let data = CFData::from_bytes(&flat);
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

fn text_request() -> Retained<VNRecognizeTextRequest> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    request.setUsesLanguageCorrection(true);
    request.setAutomaticallyDetectsLanguage(true);
    let languages: Vec<Retained<NSString>> = LANGUAGES
        .iter()
        .map(|language| NSString::from_str(language))
        .collect();
    request.setRecognitionLanguages(&NSArray::from_retained_slice(&languages));
    request
}

fn lines(picture: &RgbaImage) -> Result<Vec<Line>> {
    let image =
        to_image(picture).ok_or_else(|| Error::failed("the picture could not be handed over"))?;
    let request = text_request();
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

pub(super) fn languages() -> Result<Languages> {
    autoreleasepool(|_| {
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        let found = unsafe { request.supportedRecognitionLanguagesAndReturnError() }
            .map_err(|error| Error::failed(format!("the languages could not be listed: {error}")))?;
        Ok(Languages::new(found.iter().map(|tag| tag.to_string()).collect(), false))
    })
}

fn read_tile(picture: &RgbaImage) -> Result<Vec<ReadLine>> {
    let (width, height) = picture.dimensions();
    if width < MIN_SIDE || height < MIN_SIDE {
        return Ok(Vec::new());
    }
    let size = (f64::from(width), f64::from(height));
    autoreleasepool(|_| {
        let found = lines(picture)?
            .into_iter()
            .filter_map(|line| {
                let words: Vec<Word> = word_spans(&line.string)
                    .into_iter()
                    .map(|(text, start, length)| {
                        let rect = word_box(&line.text, start, length).unwrap_or(line.bounds);
                        to_pixels(text, rect, size)
                    })
                    .filter(|word| word.width > 0.0 && word.height > 0.0)
                    .collect();
                (!words.is_empty()).then_some(ReadLine {
                    text: line.string,
                    words,
                })
            })
            .collect();
        Ok(found)
    })
}

pub(crate) fn read(picture: &RgbaImage) -> Result<Reading> {
    let (width, height) = picture.dimensions();
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(Error::invalid(format!(
            "text is read from pictures of at most {MAX_SIDE} pixels a side"
        )));
    }
    if width < MIN_SIDE || height < MIN_SIDE {
        return Ok(Reading::default());
    }
    let found = if width <= TILE_MAX && height <= TILE_MAX {
        read_tile(picture)?
    } else {
        read_in_tiles(width, height, TILE_MAX, |tile| {
            let cut =
                imageops::crop_imm(picture, tile.x, tile.y, tile.width, tile.height).to_image();
            read_tile(&cut)
        })?
    };
    Ok(Reading {
        lines: found.into_iter().map(|line| line.words).collect(),
        latin_missing: false,
    })
}

#[cfg(test)]
mod tests {
    use objc2_core_foundation::{CGPoint, CGSize};

    use super::*;

    #[test]
    fn chinese_characters_are_words_of_their_own_and_surrogates_count_utf16() {
        let spans = word_spans("打开 Fuyu 设置");
        let words: Vec<&str> = spans.iter().map(|(text, _, _)| text.as_str()).collect();
        assert_eq!(words, ["打", "开", "Fuyu", "设", "置"]);
        assert_eq!(spans[2].1, 3);
        assert_eq!(spans[2].2, 4);
        assert_eq!(
            word_spans("😀 ok"),
            vec![("😀".to_string(), 0, 2), ("ok".to_string(), 3, 2)]
        );
    }

    #[test]
    fn vision_boxes_flip_to_top_left_pixel_coordinates() {
        let rect = CGRect::new(CGPoint::new(0.1, 0.7), CGSize::new(0.25, 0.1));
        let word = to_pixels("hi".into(), rect, (800.0, 200.0));
        assert_eq!(word.x, 80.0);
        assert!((word.y - 40.0).abs() < 0.01);
        assert_eq!(word.width, 200.0);
        assert!((word.height - 20.0).abs() < 0.01);
    }

    #[test]
    fn transparent_pixels_flatten_onto_white() {
        let rgba = [0, 0, 0, 0, 0, 0, 0, 255, 0, 0, 0, 128];
        assert_eq!(
            on_white(&rgba),
            [255, 255, 255, 255, 0, 0, 0, 255, 127, 127, 127, 255]
        );
    }

    #[test]
    fn empty_or_oversized_images_are_handled_without_calling_vision() {
        assert_eq!(read(&RgbaImage::new(0, 0)).unwrap(), Reading::default());
        for (width, height) in [(1, 1), (2, 1), (2, 2), (1, 100), (100, 2)] {
            assert_eq!(
                read(&RgbaImage::new(width, height)).unwrap(),
                Reading::default(),
                "{width}x{height}"
            );
        }
        for (width, height) in [(MAX_SIDE + 1, 1), (MAX_SIDE + 1, 3)] {
            assert_eq!(
                read(&RgbaImage::new(width, height)).unwrap_err().code,
                app_system_base::Code::Invalid,
                "{width}x{height}"
            );
        }
    }

    fn glyph(c: char) -> [u8; 7] {
        match c {
            'H' => [17, 17, 17, 31, 17, 17, 17],
            'E' => [31, 16, 16, 30, 16, 16, 31],
            'L' => [16, 16, 16, 16, 16, 16, 31],
            'O' => [14, 17, 17, 17, 17, 17, 14],
            _ => [0; 7],
        }
    }

    fn draw_letters(background: [u8; 4]) -> RgbaImage {
        let cell = 10;
        let mut picture = RgbaImage::from_pixel(800, 200, image::Rgba(background));
        for (index, c) in "HELLO HOLE".chars().enumerate() {
            for (y, bits) in glyph(c).into_iter().enumerate() {
                for x in 0..5 {
                    if bits & (16 >> x) == 0 {
                        continue;
                    }
                    let left = 60 + (index as u32 * 6 + x) * cell;
                    let top = 60 + y as u32 * cell;
                    for dot in 0..cell * cell {
                        picture.put_pixel(
                            left + dot % cell,
                            top + dot / cell,
                            image::Rgba([0, 0, 0, 255]),
                        );
                    }
                }
            }
        }
        picture
    }

    #[test]
    fn vision_reads_letters_on_white_and_transparent_backgrounds() {
        for background in [[255, 255, 255, 255], [0, 0, 0, 0]] {
            let reading = read(&draw_letters(background)).unwrap();
            let found = crate::ocr::layout::lay_out(&reading.lines);
            let upper = found.text.to_uppercase();
            assert!(upper.contains("HELLO") && upper.contains("HOLE"), "{found:?}");
            let first = found.paragraphs[0].lines[0].words[0].bounds;
            assert!(
                (45..75).contains(&first.x)
                    && (45..75).contains(&first.y)
                    && first.width > 200,
                "{first:?}"
            );
        }
    }

    #[test]
    fn vision_request_enables_automatic_language_detection_and_tiles_long_images() {
        autoreleasepool(|_| {
            let request = text_request();
            assert!(request.automaticallyDetectsLanguage());
        });
        let stamp = draw_letters([255, 255, 255, 255]);
        let mut tall = RgbaImage::from_pixel(800, 3_000, image::Rgba([255, 255, 255, 255]));
        imageops::overlay(&mut tall, &stamp, 0, 0);
        imageops::overlay(&mut tall, &stamp, 0, 2_700);
        let reading = read(&tall).unwrap();
        let found = crate::ocr::layout::lay_out(&reading.lines);
        let upper = found.text.to_uppercase();
        assert!(upper.matches("HELLO").count() >= 2, "{found:?}");
    }
}
