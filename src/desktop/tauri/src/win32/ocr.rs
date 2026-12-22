use windows::{
    core::HSTRING,
    Globalization::Language,
    Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
};

use super::{com::WinRtApartment, ocr_worker::Mode};
pub(crate) use crate::ocr_language::OcrWord;
use crate::ocr_language::{
    latin_recognizer,
    merge::{merge, wants_latin, ReadLine},
    tiles::{cut, read_in_tiles},
    Recognizer, Recognizers,
};

pub(crate) fn recognize(width: u32, height: u32, rgba: &[u8]) -> Option<String> {
    super::ocr_worker::ask(Mode::Text, width, height, rgba).flatten()
}

pub(crate) fn recognize_words(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<Vec<OcrWord>>> {
    super::ocr_worker::ask(Mode::Words, width, height, rgba).flatten()
}

pub(crate) fn recognizers() -> Option<Recognizers> {
    super::ocr_worker::ask(Mode::Languages, 0, 0, &[]).flatten()
}

pub(super) fn recognize_here(width: u32, height: u32, rgba: &[u8]) -> Option<String> {
    let lines: Vec<String> = read_lines(width, height, rgba)?
        .into_iter()
        .map(|line| join_cjk(&line.text))
        .filter(|line| !line.trim().is_empty())
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

pub(super) fn recognize_words_here(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<Vec<OcrWord>>> {
    Some(read_lines(width, height, rgba)?.into_iter().map(|line| line.words).filter(|words| !words.is_empty()).collect())
}

pub(super) fn recognizers_here() -> Option<Recognizers> {
    let _apartment = WinRtApartment::multithreaded().ok()?;
    let engine = default_engine().and_then(|engine| tag_of(&engine));
    Some(Recognizers { engine, installed: installed() })
}

fn installed() -> Vec<Recognizer> {
    OcrEngine::AvailableRecognizerLanguages()
        .map(|languages| {
            languages
                .into_iter()
                .filter_map(|language| {
                    let tag = language.LanguageTag().ok()?.to_string_lossy();
                    let name = language.DisplayName().map(|name| name.to_string_lossy()).unwrap_or_else(|_| tag.clone());
                    Some(Recognizer { tag, name })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn engine_for(tag: &str) -> Option<OcrEngine> {
    let language = Language::CreateLanguage(&HSTRING::from(tag)).ok()?;
    OcrEngine::TryCreateFromLanguage(&language).ok()
}

fn default_engine() -> Option<OcrEngine> {
    OcrEngine::TryCreateFromUserProfileLanguages().ok().or_else(|| installed().iter().find_map(|recognizer| engine_for(&recognizer.tag)))
}

fn tag_of(engine: &OcrEngine) -> Option<String> {
    Some(engine.RecognizerLanguage().ok()?.LanguageTag().ok()?.to_string_lossy())
}

fn read(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> Option<Vec<ReadLine>> {
    let result = engine.RecognizeAsync(bitmap).ok()?.join().ok()?;
    let lines = result
        .Lines()
        .ok()?
        .into_iter()
        .filter_map(|line| {
            let text = line.Text().ok()?.to_string_lossy();
            let words = line
                .Words()
                .map(|words| {
                    words
                        .into_iter()
                        .filter_map(|word| {
                            let text = word.Text().ok()?.to_string_lossy();
                            let rect = word.BoundingRect().ok()?;
                            Some(OcrWord { text, x: rect.X, y: rect.Y, width: rect.Width, height: rect.Height })
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Some(ReadLine { text, words })
        })
        .collect();
    Some(lines)
}

fn read_lines(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<ReadLine>> {
    let _apartment = WinRtApartment::multithreaded().ok()?;
    let max = OcrEngine::MaxImageDimension().ok()?;
    if width == 0 || height == 0 || rgba.len() != width as usize * height as usize * 4 {
        return None;
    }
    if width <= max && height <= max {
        return read_tile(width, height, rgba);
    }
    read_in_tiles(width, height, max, |tile| read_tile(tile.width, tile.height, &cut(rgba, width, tile)))
}

fn read_tile(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<ReadLine>> {
    let bgra = rgba_to_bgra_on_white(rgba);
    let writer = DataWriter::new().ok()?;
    writer.WriteBytes(&bgra).ok()?;
    let buffer = writer.DetachBuffer().ok()?;
    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
        BitmapAlphaMode::Premultiplied,
    )
    .ok()?;
    let engine = default_engine()?;
    let first = read(&engine, &bitmap)?;
    let latin = tag_of(&engine)
        .filter(|tag| wants_latin(tag, &first))
        .and_then(|_| {
            let installed = installed();
            latin_recognizer(installed.iter().map(|recognizer| recognizer.tag.as_str())).and_then(engine_for)
        })
        .and_then(|engine| read(&engine, &bitmap));
    Some(match latin {
        Some(latin) => merge(first, latin),
        None => first,
    })
}

fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{303F}' | '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}' | '\u{FF00}'..='\u{FFEF}')
}

pub(crate) fn join_cjk(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut joined = String::with_capacity(line.len());
    for (index, &c) in chars.iter().enumerate() {
        if c == ' ' {
            let before = index.checked_sub(1).and_then(|i| chars.get(i)).copied();
            let after = chars.get(index + 1).copied();
            if before.is_some_and(is_cjk) && after.is_some_and(is_cjk) {
                continue;
            }
        }
        joined.push(c);
    }
    joined
}

fn rgba_to_bgra_on_white(rgba: &[u8]) -> Vec<u8> {
    let mut bgra = Vec::with_capacity(rgba.len());
    for pixel in rgba.as_chunks::<4>().0 {
        let a = u32::from(pixel[3]);
        if a == 255 {
            bgra.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        } else {
            let inv = 255 - a;
            let blend = |c: u8| ((u32::from(c) * a + 255 * inv + 127) / 255) as u8;
            bgra.extend_from_slice(&[blend(pixel[2]), blend(pixel[1]), blend(pixel[0]), 255]);
        }
    }
    bgra
}

#[cfg(test)]
mod tests {
    use super::{join_cjk, rgba_to_bgra_on_white};

    #[test]
    fn spaces_between_chinese_characters_go() {
        assert_eq!(join_cjk("你 好 世 界"), "你好世界");
        assert_eq!(join_cjk("发 票 Invoice 2026 年"), "发票 Invoice 2026 年");
        assert_eq!(join_cjk("hello world"), "hello world");
    }

    #[test]
    fn transparent_pixels_composite_onto_white_bgra() {
        assert_eq!(rgba_to_bgra_on_white(&[10, 20, 30, 255]), vec![30, 20, 10, 255]);
        assert_eq!(rgba_to_bgra_on_white(&[0, 0, 0, 0]), vec![255, 255, 255, 255]);
        assert_eq!(rgba_to_bgra_on_white(&[0, 0, 0, 128]), vec![127, 127, 127, 255]);
    }
}
