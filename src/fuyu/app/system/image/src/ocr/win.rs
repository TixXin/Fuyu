use std::{marker::PhantomData, os::windows::process::CommandExt, process::Command};

use app_system_base::{Error, Result};
use image::{RgbaImage, imageops};
use fuyu_system_image::ocr::Languages;
use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::{
        System::{
            Threading::CREATE_NO_WINDOW,
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        },
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{HSTRING, w},
};

use super::{
    ReadLine, Reading, Word,
    merge::{latin_recognizer, merge, reads_cjk, wants_latin},
    tiles::read_in_tiles,
};

pub(super) fn hide_console(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW.0);
}

struct Apartment(PhantomData<*const ()>);

impl Apartment {
    fn enter() -> Result<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(failed)?;
        Ok(Self(PhantomData))
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

fn failed(error: windows::core::Error) -> Error {
    Error::failed(format!("the text could not be read: {}", error.message()))
}

fn installed() -> Vec<String> {
    OcrEngine::AvailableRecognizerLanguages()
        .map(|languages| {
            languages
                .into_iter()
                .filter_map(|language| Some(language.LanguageTag().ok()?.to_string_lossy()))
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn languages() -> Result<Languages> {
    let _apartment = Apartment::enter()?;
    let found = OcrEngine::AvailableRecognizerLanguages().map_err(failed)?;
    let mut installed = Vec::new();
    for language in found {
        installed.push(language.LanguageTag().map_err(failed)?.to_string_lossy());
    }
    Ok(Languages::new(installed, true))
}

pub(super) fn open_language_settings() -> Result<()> {
    let started = unsafe { ShellExecuteW(None, w!("open"), w!("ms-settings:regionlanguage"), None, None, SW_SHOWNORMAL) };
    if started.0 as usize > 32 {
        Ok(())
    } else {
        Err(Error::failed("the language settings could not be opened"))
    }
}

fn engine_for(tag: &str) -> Option<OcrEngine> {
    let language = Language::CreateLanguage(&HSTRING::from(tag)).ok()?;
    OcrEngine::TryCreateFromLanguage(&language).ok()
}

fn default_engine() -> Option<OcrEngine> {
    OcrEngine::TryCreateFromUserProfileLanguages()
        .ok()
        .or_else(|| installed().iter().find_map(|tag| engine_for(tag)))
}

struct Engines {
    first: OcrEngine,
    tag: String,
    latin: Option<OcrEngine>,
}

impl Engines {
    fn new() -> Result<Self> {
        let first = default_engine().ok_or_else(|| {
            Error::unsupported("no language for text recognition is installed")
        })?;
        let tag = first
            .RecognizerLanguage()
            .and_then(|language| language.LanguageTag())
            .map_err(failed)?
            .to_string_lossy();
        let latin = reads_cjk(&tag)
            .then(|| {
                let installed = installed();
                latin_recognizer(installed.iter().map(String::as_str)).and_then(engine_for)
            })
            .flatten();
        Ok(Self { first, tag, latin })
    }

    fn latin_missing(&self) -> bool {
        reads_cjk(&self.tag) && self.latin.is_none()
    }

    fn read(&self, tile: &RgbaImage) -> Result<Vec<ReadLine>> {
        let bitmap = bitmap(tile).map_err(failed)?;
        let first = lines(&self.first, &bitmap).map_err(failed)?;
        let latin = self
            .latin
            .as_ref()
            .filter(|_| wants_latin(&self.tag, &first));
        Ok(match latin {
            Some(engine) => match lines(engine, &bitmap) {
                Ok(latin) => merge(first, latin),
                Err(_) => first,
            },
            None => first,
        })
    }
}

fn on_white(rgba: &[u8]) -> Vec<u8> {
    let mut bgra = Vec::with_capacity(rgba.len());
    for pixel in rgba.as_chunks::<4>().0 {
        let alpha = u32::from(pixel[3]);
        let rest = 255 - alpha;
        let blend = |channel: u8| ((u32::from(channel) * alpha + 255 * rest + 127) / 255) as u8;
        bgra.extend_from_slice(&[blend(pixel[2]), blend(pixel[1]), blend(pixel[0]), 255]);
    }
    bgra
}

fn bitmap(tile: &RgbaImage) -> windows::core::Result<SoftwareBitmap> {
    let writer = DataWriter::new()?;
    writer.WriteBytes(&on_white(tile.as_raw()))?;
    let buffer = writer.DetachBuffer()?;
    SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        tile.width() as i32,
        tile.height() as i32,
        BitmapAlphaMode::Premultiplied,
    )
}

fn lines(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> windows::core::Result<Vec<ReadLine>> {
    let found = engine.RecognizeAsync(bitmap)?.join()?;
    let mut lines = Vec::new();
    for line in found.Lines()? {
        let mut words = Vec::new();
        for word in line.Words()? {
            let bounds = word.BoundingRect()?;
            words.push(Word {
                text: word.Text()?.to_string_lossy(),
                x: bounds.X,
                y: bounds.Y,
                width: bounds.Width,
                height: bounds.Height,
            });
        }
        lines.push(ReadLine {
            text: line.Text()?.to_string_lossy(),
            words,
        });
    }
    Ok(lines)
}

pub(crate) fn read(picture: &RgbaImage) -> Result<Reading> {
    let _apartment = Apartment::enter()?;
    let max = OcrEngine::MaxImageDimension().map_err(failed)?;
    let engines = Engines::new()?;
    let (width, height) = picture.dimensions();
    let lines = if width <= max && height <= max {
        engines.read(picture)?
    } else {
        read_in_tiles(width, height, max, |tile| {
            let cut =
                imageops::crop_imm(picture, tile.x, tile.y, tile.width, tile.height).to_image();
            engines.read(&cut)
        })?
    };
    Ok(Reading {
        lines: lines.into_iter().map(|line| line.words).collect(),
        latin_missing: engines.latin_missing(),
    })
}
