mod helper;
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

use std::{
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use app_system_base::{Error, Result};
use fuyu_system_image::{
    Rect,
    ocr::{Codes, Languages, Look, Recognized},
};
use image::{RgbaImage, imageops};

use crate::{
    load::{Loader, decode},
    pictures,
};

pub use helper::{OCR_HELPER, read_picture};
pub use service::OcrService;

const TEXT: Duration = Duration::from_secs(30);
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

    fn languages(&self) -> Result<Languages> {
        Err(Error::unsupported("this system cannot read text"))
    }

    fn open_language_settings(&self) -> Result<()> {
        Err(Error::unsupported("languages cannot be added here"))
    }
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

    #[cfg(windows)]
    fn languages(&self) -> Result<Languages> {
        win::languages()
    }

    #[cfg(windows)]
    fn open_language_settings(&self) -> Result<()> {
        win::open_language_settings()
    }

    #[cfg(target_os = "macos")]
    fn languages(&self) -> Result<Languages> {
        mac::languages()
    }
}

pub struct Reader {
    loader: Loader,
    engine: Option<Box<dyn Engine>>,
    active: Mutex<Weak<Job>>,
}

struct Job {
    owner: String,
    until: Instant,
    cancelled: AtomicBool,
}

impl Job {
    fn check(&self) -> Result<()> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(Error::gone("text recognition was cancelled"));
        }
        if Instant::now() >= self.until {
            return Err(Error::timeout("text recognition took too long"));
        }
        Ok(())
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

struct Part {
    picture: RgbaImage,
    x: u32,
    y: u32,
}

impl Reader {
    pub fn new(loader: Loader) -> Self {
        Self { loader, engine: None, active: Mutex::default() }
    }

    pub fn with_engine(loader: Loader, engine: Box<dyn Engine>) -> Self {
        Self { engine: Some(engine), ..Self::new(loader) }
    }

    fn engine(&self) -> &dyn Engine {
        match &self.engine {
            Some(engine) => engine.as_ref(),
            None => &System,
        }
    }

    pub fn languages(&self) -> Result<Languages> {
        self.engine().languages()
    }

    pub fn open_language_settings(&self) -> Result<()> {
        self.engine().open_language_settings()
    }

    fn reserve(&self, owner: &str) -> Result<Arc<Job>> {
        let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        if active.upgrade().is_some() {
            return Err(Error::busy("text recognition is already in progress"));
        }
        let job = Arc::new(Job {
            owner: owner.to_owned(),
            until: Instant::now() + TEXT,
            cancelled: AtomicBool::new(false),
        });
        *active = Arc::downgrade(&job);
        Ok(job)
    }

    pub fn release(&self, owner: &str) {
        let active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(job) = active.upgrade().filter(|job| job.owner == owner) {
            job.cancel();
        }
    }

    pub fn recognize(&self, owner: &str, request: Look) -> Result<Recognized> {
        let job = self.reserve(owner)?;
        self.run(&job, request)
    }

    fn run(&self, job: &Job, request: Look) -> Result<Recognized> {
        job.check()?;
        let bytes = self.loader.bytes(&job.owner, &request.source)?;
        job.check()?;
        let result = match &self.engine {
            Some(engine) => Self::read(engine.as_ref(), &bytes, request.region),
            None => helper::recognize(job, &bytes, request.region),
        };
        job.check()?;
        result
    }

    fn read(engine: &dyn Engine, bytes: &Arc<Vec<u8>>, region: Option<Rect>) -> Result<Recognized> {
        let part = Self::part(decode(bytes)?, region)?;
        let (width, height) = part.picture.dimensions();
        let (across, down) = readable_size(width, height);
        let picture = if (across, down) == (width, height) {
            part.picture
        } else {
            imageops::resize(&part.picture, across, down, imageops::FilterType::Triangle)
        };
        let mut reading = engine.read(picture)?;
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
        let part = Self::part(self.loader.picture(owner, &request.source)?, request.region)?;
        let mut codes = qr::read(&part.picture);
        for code in &mut codes {
            code.bounds = code.bounds.with_x(code.bounds.x + part.x as i32).with_y(code.bounds.y + part.y as i32);
        }
        Ok(Codes::new(codes))
    }

    fn part(picture: RgbaImage, region: Option<Rect>) -> Result<Part> {
        let Some(region) = region else {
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
