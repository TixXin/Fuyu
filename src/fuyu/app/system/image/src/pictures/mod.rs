mod canvas;
mod effects;
mod encode;
mod icon;
pub(crate) mod scroll;
mod service;
mod stitch;

use std::{
    collections::{HashMap, HashSet},
    io::Write,
    sync::{Arc, Condvar, Mutex, PoisonError},
    time::Duration,
};

use app_system_base::{
    Error, Result,
    path::to_slash,
    place::{self, DataDir, Places},
    replace,
    reply::{Call, Calls},
    trace::{self, Touch, Tracer, What, record},
};
use fuyu_system_image::{
    Bytes, Source,
    image::{
        Format, IconOf, Info, MAX_ICON_SIDE, MAX_INLINE, MAX_STEPS, MAX_THUMBNAIL_SIDE, Made,
        Output, Probe, Run, Step, Thumbnail,
    },
};
use image::{DynamicImage, RgbaImage};

use crate::load::{self, Loader, Stamp};

pub use service::ImageService;

pub(crate) use canvas::{crop, within};

const CACHED: usize = 256;
const CACHED_BYTES: usize = 16 * 1024 * 1024;
const APPS: &str = "shell:";
const GATE_WAIT: Duration = Duration::from_millis(50);

struct Gate {
    limit: usize,
    active: Mutex<usize>,
    ready: Condvar,
}

struct Permit<'a>(&'a Gate);

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        let mut active = self.0.active.lock().unwrap_or_else(PoisonError::into_inner);
        *active = active.saturating_sub(1);
        self.0.ready.notify_one();
    }
}

impl Gate {
    fn new(limit: usize) -> Self {
        Self {
            limit,
            active: Mutex::new(0),
            ready: Condvar::new(),
        }
    }

    fn acquire(&self, call: &Call) -> Result<Permit<'_>> {
        let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            call.check()?;
            if *active < self.limit {
                *active += 1;
                return Ok(Permit(self));
            }
            let (guard, _) = self
                .ready
                .wait_timeout(active, GATE_WAIT)
                .unwrap_or_else(PoisonError::into_inner);
            active = guard;
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    name: String,
    stamp: Option<(u64, std::time::SystemTime)>,
    side: u32,
    icon: bool,
}

#[derive(Clone)]
struct Small {
    width: u32,
    height: u32,
    png: Arc<Vec<u8>>,
}

#[derive(Default)]
struct Cache {
    held: HashMap<Key, Small>,
    bytes: usize,
}

impl Cache {
    fn keep(&mut self, key: Key, small: Small) {
        if small.png.len() > CACHED_BYTES {
            return;
        }
        if self.held.len() >= CACHED || self.bytes + small.png.len() > CACHED_BYTES {
            self.held.clear();
            self.bytes = 0;
        }
        self.bytes += small.png.len();
        if let Some(before) = self.held.insert(key, small) {
            self.bytes -= before.png.len();
        }
    }
}

struct Icons {
    places: Places,
    tracer: Tracer,
    noted: Mutex<HashSet<String>>,
    line: icon::Line,
}

impl Icons {
    fn note(&self, plugin: &str) {
        let mut noted = self.noted.lock().unwrap_or_else(PoisonError::into_inner);
        if noted.insert(plugin.to_owned()) {
            let detail = "read icons of files outside the plugin folder";
            record(&self.tracer, plugin, What::OutsideFile, detail);
        }
    }
}

pub struct Pictures {
    loader: Loader,
    icons: Icons,
    cache: Mutex<Cache>,
    calls: Calls,
    gate: Gate,
    icon_calls: Calls,
}

impl Pictures {
    pub fn new(loader: Loader, data_dir: DataDir, tracer: Tracer) -> Self {
        Self {
            loader,
            icons: Icons {
                places: Places::new(data_dir, trace::silent()),
                tracer,
                noted: Mutex::default(),
                line: icon::Line::new(icon::of),
            },
            cache: Mutex::default(),
            calls: Calls::new(32),
            gate: Gate::new(4),
            icon_calls: Calls::new(64),
        }
    }

    pub fn info(&self, owner: &str, request: Probe) -> Result<Info> {
        self.info_for(owner, request, &Call::default())
    }

    fn info_for(&self, owner: &str, request: Probe, call: &Call) -> Result<Info> {
        let _permit = self.gate.acquire(call)?;
        let ((width, height, format), size) = match &request.source {
            Source::Path(path) => {
                let file = self.loader.file(owner, path)?;
                (load::probe_file(&file)?, file.size)
            }
            source => {
                let bytes = self.loader.bytes(owner, source)?;
                let size = bytes.len() as u64;
                (load::probe_bytes(bytes)?, size)
            }
        };
        Ok(Info::new(width, height, format, size))
    }

    pub fn run(&self, owner: &str, request: Run) -> Result<Made> {
        self.run_for(owner, request, &Call::default())
    }

    fn run_for(&self, owner: &str, request: Run, call: &Call) -> Result<Made> {
        let _permit = self.gate.acquire(call)?;
        if request.steps.len() > MAX_STEPS {
            return Err(Error::invalid(format!("at most {MAX_STEPS} steps at once")));
        }
        let format = encode::chosen(request.format, &request.output)?;
        let mut picture = self.loader.picture(owner, &request.source)?;
        for step in &request.steps {
            call.check()?;
            picture = self.apply(owner, picture, step)?;
        }
        let (width, height) = picture.dimensions();
        call.check()?;
        let data = encode::encode(&picture, format, request.quality)?;
        drop(picture);
        self.store(owner, (width, height), format, data, &request.output, call)
    }

    fn apply(&self, owner: &str, mut picture: RgbaImage, step: &Step) -> Result<RgbaImage> {
        Ok(match step {
            Step::Crop(rect) => canvas::crop(&picture, *rect)?,
            Step::Resize(wanted) => canvas::resize(picture, *wanted)?,
            Step::Rotate(turn) => canvas::turn(&picture, *turn),
            Step::Flip(axis) => canvas::flip(&picture, *axis),
            Step::Mosaic(wanted) => {
                effects::mosaic(&mut picture, *wanted)?;
                picture
            }
            Step::Blur(wanted) => {
                effects::blur(&mut picture, *wanted)?;
                picture
            }
            Step::Round(radius) => {
                effects::round(&mut picture, *radius);
                picture
            }
            Step::Padding(padding) => canvas::pad(picture, *padding)?,
            Step::Shadow(layers) => {
                effects::shadow(&mut picture, layers)?;
                picture
            }
            Step::Background(fill) => canvas::background(picture, *fill),
            Step::Stitch(wanted) => stitch::stitch(picture, wanted, &mut |source| {
                self.loader.picture(owner, source)
            })?,
        })
    }

    pub fn thumbnail(&self, owner: &str, request: Thumbnail) -> Result<Made> {
        self.thumbnail_for(owner, request, &Call::default())
    }

    fn thumbnail_for(&self, owner: &str, request: Thumbnail, call: &Call) -> Result<Made> {
        let _permit = self.gate.acquire(call)?;
        let side = request.side;
        if side == 0 || side > MAX_THUMBNAIL_SIDE {
            return Err(Error::invalid(format!(
                "a thumbnail is 1 to {MAX_THUMBNAIL_SIDE} pixels"
            )));
        }
        let small = match &request.source {
            Source::Path(path) => {
                let file = self.loader.file(owner, path)?;
                let make = || shrink(Arc::new(load::read(&file)?), side);
                if matches!(request.output, Output::File(_)) {
                    make()?
                } else {
                    self.cached(key_of(&file, side, false), make)?
                }
            }
            source => shrink(self.loader.bytes(owner, source)?, side)?,
        };
        self.hand_over(owner, small, &request.output, call)
    }

    pub fn icon_of(&self, owner: &str, request: IconOf) -> Result<Made> {
        self.icon_of_for(owner, request, &Call::default())
    }

    fn icon_of_for(&self, owner: &str, request: IconOf, call: &Call) -> Result<Made> {
        let side = request.side;
        if side == 0 || side > MAX_ICON_SIDE {
            return Err(Error::invalid(format!(
                "an icon is 1 to {MAX_ICON_SIDE} pixels"
            )));
        }
        let key = if request.path.starts_with(APPS) {
            Key {
                name: request.path,
                stamp: None,
                side,
                icon: true,
            }
        } else {
            let place = self
                .icons
                .places
                .follow(owner, &request.path, Touch::Read)?;
            if place.outside {
                self.icons.note(owner);
            }
            let path = place.path;
            let found = std::fs::metadata(&path).map_err(|error| place::failed(&path, &error))?;
            Key {
                name: path.to_string_lossy().into_owned(),
                stamp: found
                    .modified()
                    .ok()
                    .map(|modified| (found.len(), modified)),
                side,
                icon: true,
            }
        };
        let name = key.name.clone();
        let small = self.cached(key, || {
            let picture = self.icons.line.of(&name, side, call)?;
            let (width, height) = picture.dimensions();
            Ok(Small {
                width,
                height,
                png: Arc::new(encode::encode(&picture, Format::Png, None)?),
            })
        })?;
        self.hand_over(owner, small, &request.output, call)
    }

    fn cached(&self, key: Key, make: impl FnOnce() -> Result<Small>) -> Result<Small> {
        let lock = || self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(small) = lock().held.get(&key) {
            return Ok(small.clone());
        }
        let small = make()?;
        lock().keep(key, small.clone());
        Ok(small)
    }

    fn hand_over(&self, owner: &str, small: Small, output: &Output, call: &Call) -> Result<Made> {
        let data = Arc::unwrap_or_clone(small.png);
        self.store(
            owner,
            (small.width, small.height),
            Format::Png,
            data,
            output,
            call,
        )
    }

    fn store(
        &self,
        owner: &str,
        (width, height): (u32, u32),
        format: Format,
        data: Vec<u8>,
        output: &Output,
        call: &Call,
    ) -> Result<Made> {
        call.check()?;
        let mut made = Made::new(width, height, format, data.len() as u64);
        match output {
            Output::Blob => {
                let blobs = self.loader.blobs();
                let id = blobs.put(owner, data)?;
                if let Err(error) = call.check() {
                    blobs.remove(owner, id);
                    return Err(error);
                }
                made.blob = Some(id);
            }
            Output::File(written) => {
                let place = self.loader.places().reach(owner, written, Touch::Write)?;
                replace::refuse_link(&place.path)?;
                replace::publish(&place.path, !place.outside, true, call, |file| {
                    for chunk in data.chunks(64 * 1024) {
                        call.check_io()?;
                        file.write_all(chunk)?;
                    }
                    Ok(())
                })
                .map_err(|error| place::failed(&place.path, &error))?;
                made.path = Some(to_slash(&place.path));
            }
            Output::Inline => {
                if made.size > MAX_INLINE {
                    return Err(Error::invalid(format!(
                        "{} bytes are too many to hand over; ask for a blob or a file",
                        made.size
                    )));
                }
                made.bytes = Some(Bytes(data));
            }
        }
        Ok(made)
    }
}

fn key_of(file: &Stamp, side: u32, icon: bool) -> Key {
    Key {
        name: file.path.to_string_lossy().into_owned(),
        stamp: file.modified.map(|modified| (file.size, modified)),
        side,
        icon,
    }
}

fn shrink(bytes: Arc<Vec<u8>>, side: u32) -> Result<Small> {
    let (mut picture, orientation) = load::decode_raw(bytes)?;
    let (width, height) = (picture.width(), picture.height());
    let scale = f64::from(side) / f64::from(width.max(height));
    if scale < 1.0 {
        let scaled = |length: u32| ((f64::from(length) * scale).round() as u32).max(1);
        if picture.as_flat_samples_u16().is_some() {
            picture = DynamicImage::ImageRgba8(picture.into_rgba8());
        }
        picture = picture.thumbnail_exact(scaled(width), scaled(height));
    }
    picture.apply_orientation(orientation);
    let picture = picture.into_rgba8();
    let (width, height) = picture.dimensions();
    Ok(Small {
        width,
        height,
        png: Arc::new(encode::encode(&picture, Format::Png, None)?),
    })
}

#[cfg(test)]
mod tests;
