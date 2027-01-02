use std::{
    io::Write,
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

use app_system_base::{
    Error, Result,
    path::{from_slash, to_slash},
    place, replace,
    reply::Call,
    trace::{Touch, record_file},
};
use fuyu_system_capture::screen::{
    Capture, Captured, Color, Display, Point, ReadTargets, Rect, Source, Target, Targets,
};
use image::{
    ExtendedColorType, ImageEncoder,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};

use super::{Rgba, Screens};

pub const MAX_SIDE: i32 = 32_767;
pub const MAX_PIXELS: i64 = 1 << 26;
const WINDOWS_WITH_CONTROLS: usize = 8;
const CONTROLS_PER_WINDOW: usize = 4000;
const CONTROLS_BUDGET: Duration = Duration::from_millis(2500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Rgba,
}

impl Picture {
    pub fn blank(width: u32, height: u32) -> Self {
        let dots = (width as usize).saturating_mul(height as usize);
        Self {
            width,
            height,
            rgba: Rgba::blank(dots.saturating_mul(4)),
        }
    }
}

pub trait Camera: Send + Sync {
    fn region(&self, area: Rect) -> Result<Picture>;
    fn display(&self, display: &Display) -> Result<Picture>;
    fn each_display(&self, displays: &[Display]) -> Vec<Result<Picture>> {
        displays.iter().map(|display| self.display(display)).collect()
    }
    fn window(&self, window: &str) -> Result<(Rect, Picture)>;
    fn shadowed_window(&self, _window: &str) -> Result<(Rect, Picture)> {
        Err(Error::unsupported("this system cannot keep a window's shadow"))
    }
    fn windows(&self) -> Result<Vec<(String, Rect)>>;
    fn parts(&self, window: &str, limit: usize) -> Vec<Rect>;
    fn has_parts(&self, _window: &str) -> bool {
        true
    }
}

pub fn overlap(first: Rect, second: Rect) -> Option<Rect> {
    let end = |start: i32, length: i32| i64::from(start) + i64::from(length.max(0));
    let left = first.x.max(second.x);
    let top = first.y.max(second.y);
    let right = end(first.x, first.width).min(end(second.x, second.width));
    let bottom = end(first.y, first.height).min(end(second.y, second.height));
    let width = i32::try_from(right - i64::from(left)).ok()?;
    let height = i32::try_from(bottom - i64::from(top)).ok()?;
    (width > 0 && height > 0).then_some(Rect::new(left, top, width, height))
}

impl Screens {
    pub fn capture(&self, plugin: &str, request: Capture) -> Result<Captured> {
        self.capture_for(plugin, request, &Call::default())
    }

    pub(crate) fn capture_for(
        &self,
        plugin: &str,
        request: Capture,
        call: &Call,
    ) -> Result<Captured> {
        call.check()?;
        let to = request.to.as_deref();
        let file = match (&self.blobs, to) {
            (Some(_), Some(to)) => {
                check_destination(to)?;
                None
            }
            (Some(_), None) => None,
            (None, Some(to)) => Some(destination(to)?),
            (None, None) => return Err(Error::unsupported("name a file to save the picture to")),
        };
        let (area, picture) = match &request.source {
            Source::Window(window) if request.window_shadow => self.camera.shadowed_window(window)?,
            source => self.take(source)?,
        };
        call.check()?;
        let png = encode(&picture)?;
        call.check()?;
        let (blob, path) = match &self.blobs {
            Some(blobs) => {
                let id = blobs.put(plugin, png)?;
                if let Err(error) = call.check() {
                    blobs.remove(plugin, id);
                    return Err(error);
                }
                let saved = to
                    .map(|to| blobs.save_for(plugin, id, to, call))
                    .transpose();
                match saved {
                    Ok(path) => {
                        if let Err(error) = call.check() {
                            blobs.remove(plugin, id);
                            return Err(error);
                        }
                        (Some(id), path)
                    }
                    Err(error) => {
                        blobs.remove(plugin, id);
                        return Err(error);
                    }
                }
            }
            None => (
                None,
                file.map(|file| self.write(plugin, &file, &png, call))
                    .transpose()?,
            ),
        };
        Ok(Captured::new(area).with_blob(blob).with_path(path))
    }

    fn write(&self, plugin: &str, to: &Path, png: &[u8], call: &Call) -> Result<String> {
        replace::refuse_link(to)?;
        replace::publish(to, false, true, call, |file| {
            for chunk in png.chunks(64 * 1024) {
                call.check_io()?;
                file.write_all(chunk)?;
            }
            Ok(())
        })
        .map_err(|error| place::failed(to, &error))?;
        record_file(&self.trace, plugin, Touch::Write, &to_slash(to));
        Ok(to_slash(to))
    }

    pub fn pixel(&self, at: Point) -> Result<Color> {
        let dot = Rect::new(at.x, at.y, 1, 1);
        let (_, picture) = self.take(&Source::Region(dot))?;
        match picture.rgba[..] {
            [r, g, b, ..] => Ok(Color::new(r, g, b)),
            _ => Err(Error::failed("the screen gave no pixel")),
        }
    }

    pub fn targets(&self, request: ReadTargets) -> Result<Targets> {
        let windows = self.camera.windows()?;
        let parts = if request.controls {
            self.controls(&windows)
        } else {
            Vec::new()
        };
        let mut parts = parts.into_iter();
        let targets = windows.into_iter().map(|(window, bounds)| Target::new(window, bounds, parts.next().unwrap_or_default()));
        Ok(Targets::new(targets.collect()))
    }

    pub(crate) fn outlines(&self) -> Result<Vec<(String, Rect)>> {
        self.camera.windows()
    }

    pub(crate) fn controls(&self, windows: &[(String, Rect)]) -> Vec<Vec<Rect>> {
        let started = Instant::now();
        let mut asked = 0;
        let read = windows
            .iter()
            .map(|(window, bounds)| {
                if asked >= WINDOWS_WITH_CONTROLS
                    || started.elapsed() > CONTROLS_BUDGET
                    || !self.camera.has_parts(window)
                {
                    return Vec::new();
                }
                asked += 1;
                let found = self.camera.parts(window, CONTROLS_PER_WINDOW);
                found
                    .into_iter()
                    .filter_map(|part| overlap(part, *bounds))
                    .collect()
            });
        read.collect()
    }

    pub(crate) fn take_each(&self, displays: &[Display]) -> Vec<Result<Picture>> {
        self.camera.each_display(displays)
    }

    pub(crate) fn take(&self, source: &Source) -> Result<(Rect, Picture)> {
        match source {
            Source::Display(id) => {
                let displays = self.monitors.displays()?;
                let display = displays
                    .iter()
                    .find(|display| display.id == *id)
                    .ok_or_else(|| Error::not_found("no such display"))?;
                Ok((display.bounds, self.camera.display(display)?))
            }
            Source::Region(area) => {
                self.check(*area)?;
                Ok((*area, self.camera.region(*area)?))
            }
            Source::Window(window) => self.camera.window(window),
        }
    }

    fn check(&self, area: Rect) -> Result<()> {
        if area.width <= 0 || area.height <= 0 {
            return Err(Error::invalid("the rectangle is empty"));
        }
        let pixels = i64::from(area.width) * i64::from(area.height);
        if area.width > MAX_SIDE || area.height > MAX_SIDE || pixels > MAX_PIXELS {
            return Err(Error::invalid("the rectangle is too large"));
        }
        let displays = self.monitors.displays()?;
        if !displays
            .iter()
            .any(|one| overlap(area, one.bounds).is_some())
        {
            return Err(Error::not_found("the rectangle is outside every display"));
        }
        Ok(())
    }
}

fn destination(to: &str) -> Result<PathBuf> {
    if to.is_empty() || to.contains('\0') {
        return Err(Error::invalid("that is not a path"));
    }
    let path = from_slash(to);
    if !path.is_absolute() {
        return Err(Error::invalid("give a full path to save to"));
    }
    if !path.parent().is_some_and(Path::is_dir) {
        return Err(Error::not_found("the folder to save into does not exist"));
    }
    if path.is_dir() {
        return Err(Error::invalid("the path to save to is a folder"));
    }
    replace::refuse_link(&path)?;
    Ok(path)
}

fn check_destination(to: &str) -> Result<()> {
    if to.is_empty() || to.contains('\0') {
        return Err(Error::invalid("that is not a path"));
    }
    let path = from_slash(to);
    if path.is_absolute() {
        destination(to).map(drop)
    } else if path.has_root()
        || matches!(path.components().next(), Some(Component::Prefix(_)))
    {
        Err(Error::invalid(
            "give a full path, or one relative to the data folder",
        ))
    } else {
        Ok(())
    }
}

pub(crate) fn encode(picture: &Picture) -> Result<Vec<u8>> {
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Adaptive)
        .write_image(
            &picture.rgba,
            picture.width,
            picture.height,
            ExtendedColorType::Rgba8,
        )
        .map_err(|error| Error::failed(format!("the picture cannot be encoded: {error}")))?;
    Ok(png)
}

#[cfg(test)]
pub(super) mod tests;
