use std::ffi::c_void;

use app_system_base::{Error, Result};
use fuyu_system_capture::screen::{Display, Rect};

use super::{Camera, Picture, System, mac, shot::overlap};

const ON_SCREEN: u32 = 1;
const INCLUDING_WINDOW: u32 = 1 << 3;
const WITHOUT_DESKTOP: u32 = 1 << 4;
const IGNORE_FRAMING: u32 = 1;
const BEST_RESOLUTION: u32 = 1 << 3;
const RGBA_PREMULTIPLIED_BIG: u32 = 1 | (4 << 12);
const INT64: isize = 4;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

type Ref = *const c_void;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGWindowNumber: Ref;
    static kCGWindowLayer: Ref;
    static kCGWindowBounds: Ref;
    static kCGWindowSharingState: Ref;
    static CGRectNull: CGRect;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGWindowListCreateImage(area: CGRect, list: u32, window: u32, image: u32) -> Ref;
    fn CGWindowListCopyWindowInfo(list: u32, window: u32) -> Ref;
    fn CGRectMakeWithDictionaryRepresentation(dictionary: Ref, rect: *mut CGRect) -> bool;
    fn CGImageGetWidth(image: Ref) -> usize;
    fn CGImageGetHeight(image: Ref) -> usize;
    fn CGColorSpaceCreateDeviceRGB() -> Ref;
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits: usize,
        row: usize,
        space: Ref,
        info: u32,
    ) -> Ref;
    fn CGContextDrawImage(context: Ref, area: CGRect, image: Ref);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: Ref);
    fn CFArrayGetCount(array: Ref) -> isize;
    fn CFArrayGetValueAtIndex(array: Ref, index: isize) -> Ref;
    fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
    fn CFNumberGetValue(number: Ref, kind: isize, value: *mut c_void) -> bool;
}

struct Owned(Ref);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

fn allowed() -> Result<()> {
    if unsafe { CGPreflightScreenCaptureAccess() } {
        return Ok(());
    }
    Err(Error::os_permission(
        "screen-recording",
        "screen recording is not allowed",
    ))
}

fn scale_at(displays: &[Display], area: Rect) -> f64 {
    let found = displays
        .iter()
        .find(|display| overlap(display.bounds, area).is_some());
    found
        .map_or(1.0, |display| f64::from(display.scale))
        .max(1.0)
}

fn image(area: CGRect, list: u32, window: u32, options: u32) -> Result<Picture> {
    let image = Owned(unsafe { CGWindowListCreateImage(area, list, window, options) });
    if image.0.is_null() {
        return Err(Error::failed("the screen could not be read"));
    }
    let (width, height) = unsafe { (CGImageGetWidth(image.0), CGImageGetHeight(image.0)) };
    if width == 0 || height == 0 {
        return Err(Error::failed("the screen could not be read"));
    }
    let mut rgba = vec![0u8; width * height * 4];
    let space = Owned(unsafe { CGColorSpaceCreateDeviceRGB() });
    let context = Owned(unsafe {
        CGBitmapContextCreate(
            rgba.as_mut_ptr().cast(),
            width,
            height,
            8,
            width * 4,
            space.0,
            RGBA_PREMULTIPLIED_BIG,
        )
    });
    if context.0.is_null() {
        return Err(Error::failed("the picture could not be read"));
    }
    let whole = CGRect {
        x: 0.0,
        y: 0.0,
        width: width as f64,
        height: height as f64,
    };
    unsafe { CGContextDrawImage(context.0, whole, image.0) };
    drop(context);
    Ok(Picture {
        width: width as u32,
        height: height as u32,
        rgba,
    })
}

fn points(area: Rect, scale: f64) -> CGRect {
    CGRect {
        x: f64::from(area.x) / scale,
        y: f64::from(area.y) / scale,
        width: f64::from(area.width) / scale,
        height: f64::from(area.height) / scale,
    }
}

fn number(dictionary: Ref, key: Ref) -> Option<i64> {
    let value = unsafe { CFDictionaryGetValue(dictionary, key) };
    if value.is_null() {
        return None;
    }
    let mut found = 0i64;
    unsafe { CFNumberGetValue(value, INT64, (&raw mut found).cast()) }.then_some(found)
}

fn shown(list: u32, window: u32) -> Vec<(u32, i64, i64, CGRect)> {
    let array = Owned(unsafe { CGWindowListCopyWindowInfo(list, window) });
    if array.0.is_null() {
        return Vec::new();
    }
    let count = unsafe { CFArrayGetCount(array.0) };
    (0..count)
        .filter_map(|index| {
            let entry = unsafe { CFArrayGetValueAtIndex(array.0, index) };
            let id = u32::try_from(number(entry, unsafe { kCGWindowNumber })?).ok()?;
            let layer = number(entry, unsafe { kCGWindowLayer })?;
            let sharing = number(entry, unsafe { kCGWindowSharingState }).unwrap_or(1);
            let bounds = unsafe { CFDictionaryGetValue(entry, kCGWindowBounds) };
            let mut area = CGRect::default();
            let read = !bounds.is_null()
                && unsafe { CGRectMakeWithDictionaryRepresentation(bounds, &mut area) };
            read.then_some((id, layer, sharing, area))
        })
        .collect()
}

fn pixels(area: CGRect, displays: &[Display]) -> Option<Rect> {
    let inside = |display: &&Display| {
        let scale = f64::from(display.scale).max(1.0);
        let middle = (
            (area.x + area.width / 2.0) * scale,
            (area.y + area.height / 2.0) * scale,
        );
        let bounds = display.bounds;
        middle.0 >= f64::from(bounds.x)
            && middle.0 < f64::from(bounds.x + bounds.width)
            && middle.1 >= f64::from(bounds.y)
            && middle.1 < f64::from(bounds.y + bounds.height)
    };
    let scale = displays
        .iter()
        .find(inside)
        .map_or(1.0, |display| f64::from(display.scale).max(1.0));
    let whole = |value: f64| (value * scale).round() as i32;
    let found = Rect {
        x: whole(area.x),
        y: whole(area.y),
        width: whole(area.width),
        height: whole(area.height),
    };
    (found.width > 0 && found.height > 0).then_some(found)
}

impl Camera for System {
    fn region(&self, area: Rect) -> Result<Picture> {
        allowed()?;
        let area = points(area, scale_at(&mac::displays(), area));
        image(area, ON_SCREEN, 0, BEST_RESOLUTION)
    }

    fn display(&self, display: &Display) -> Result<Picture> {
        self.region(display.bounds)
    }

    fn window(&self, window: &str) -> Result<(Rect, Picture)> {
        let id: u32 = window
            .parse()
            .map_err(|_| Error::invalid("not a window id"))?;
        allowed()?;
        let found = shown(INCLUDING_WINDOW, id)
            .into_iter()
            .find(|entry| entry.0 == id)
            .and_then(|entry| pixels(entry.3, &mac::displays()))
            .ok_or_else(|| Error::gone("the window is closed"))?;
        let picture = image(
            unsafe { CGRectNull },
            INCLUDING_WINDOW,
            id,
            IGNORE_FRAMING | BEST_RESOLUTION,
        )?;
        let area = Rect {
            width: picture.width as i32,
            height: picture.height as i32,
            ..found
        };
        Ok((area, picture))
    }

    fn windows(&self) -> Result<Vec<(String, Rect)>> {
        allowed()?;
        let displays = mac::displays();
        Ok(shown(ON_SCREEN | WITHOUT_DESKTOP, 0)
            .into_iter()
            .filter(|entry| entry.1 == 0 && entry.2 != 0)
            .filter_map(|entry| Some((entry.0.to_string(), pixels(entry.3, &displays)?)))
            .collect())
    }

    fn parts(&self, _: &str, _: usize) -> Vec<Rect> {
        Vec::new()
    }
}
