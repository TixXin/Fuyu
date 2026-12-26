mod layout;
#[cfg(any(windows, test))]
mod merge;
mod qr;
mod service;
#[cfg(any(windows, test))]
mod tiles;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

use std::sync::{Mutex, PoisonError};

use app_system_base::{Error, Result};
use fuyu_system_image::{
    Rect,
    ocr::{Codes, Look, Recognized},
};
use image::{RgbaImage, imageops};

use crate::{load::Loader, pictures};

pub use service::OcrService;

const MAX_PIXELS: u64 = 16_000_000;
const MAX_LONG_SIDE: u32 = 16_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReadLine {
    pub text: String,
    pub words: Vec<Word>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reading {
    pub lines: Vec<Vec<Word>>,
    pub latin_missing: bool,
}

pub trait Engine: Send + Sync {
    fn read(&self, picture: RgbaImage) -> Result<Reading>;
}

struct System;

impl Engine for System {
    #[cfg(windows)]
    fn read(&self, picture: RgbaImage) -> Result<Reading> {
        win::read(&picture)
    }

    #[cfg(target_os = "macos")]
    fn read(&self, picture: RgbaImage) -> Result<Reading> {
        mac::read(&picture)
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    fn read(&self, _: RgbaImage) -> Result<Reading> {
        Err(Error::unsupported("this system cannot read text"))
    }
}

pub struct Reader {
    loader: Loader,
    engine: Box<dyn Engine>,
    one_at_a_time: Mutex<()>,
}

struct Part {
    picture: RgbaImage,
    x: u32,
    y: u32,
}

impl Reader {
    pub fn new(loader: Loader) -> Self {
        Self::with_engine(loader, Box::new(System))
    }

    pub fn with_engine(loader: Loader, engine: Box<dyn Engine>) -> Self {
        Self {
            loader,
            engine,
            one_at_a_time: Mutex::new(()),
        }
    }

    pub fn recognize(&self, owner: &str, request: Look) -> Result<Recognized> {
        let _one = self
            .one_at_a_time
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let part = self.part(owner, &request)?;
        let (width, height) = part.picture.dimensions();
        let (across, down) = readable_size(width, height);
        let picture = if (across, down) == (width, height) {
            part.picture
        } else {
            imageops::resize(&part.picture, across, down, imageops::FilterType::Triangle)
        };
        let mut reading = self.engine.read(picture)?;
        let scale_x = width as f32 / across as f32;
        let scale_y = height as f32 / down as f32;
        for word in reading.lines.iter_mut().flatten() {
            word.x = word.x * scale_x + part.x as f32;
            word.y = word.y * scale_y + part.y as f32;
            word.width *= scale_x;
            word.height *= scale_y;
        }
        let mut recognized = layout::lay_out(&reading.lines);
        recognized.latin_missing = reading.latin_missing;
        Ok(recognized)
    }

    pub fn read_qr(&self, owner: &str, request: Look) -> Result<Codes> {
        let part = self.part(owner, &request)?;
        let mut codes = qr::read(&part.picture);
        for code in &mut codes {
            code.bounds = Rect {
                x: code.bounds.x + part.x as i32,
                y: code.bounds.y + part.y as i32,
                ..code.bounds
            };
        }
        Ok(Codes { codes })
    }

    fn part(&self, owner: &str, request: &Look) -> Result<Part> {
        let picture = self.loader.picture(owner, &request.source)?;
        let Some(region) = request.region else {
            return Ok(Part {
                picture,
                x: 0,
                y: 0,
            });
        };
        let area = pictures::within(region, picture.width(), picture.height())
            .ok_or_else(|| Error::invalid("that part lies outside the picture"))?;
        Ok(Part {
            picture: pictures::crop(&picture, region)?,
            x: area.x,
            y: area.y,
        })
    }
}

fn readable_size(width: u32, height: u32) -> (u32, u32) {
    let by_pixels = (MAX_PIXELS as f64 / (f64::from(width) * f64::from(height)).max(1.0)).sqrt();
    let by_side = f64::from(MAX_LONG_SIDE) / f64::from(width.max(height).max(1));
    let scale = by_pixels.min(by_side);
    if scale >= 1.0 {
        return (width, height);
    }
    let scaled = |side: u32| ((f64::from(side) * scale) as u32).max(1);
    (scaled(width), scaled(height))
}

#[cfg(test)]
mod tests;
