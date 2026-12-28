#[path = "mac/compose.rs"]
mod compose;
#[path = "mac/controls.rs"]
mod controls;
#[path = "mac/patience.rs"]
mod patience;
#[path = "mac/permission.rs"]
mod permission;
#[path = "mac/sck.rs"]
mod sck;
#[path = "mac/straight.rs"]
mod straight;

#[cfg(test)]
#[path = "mac/tests.rs"]
mod tests;

use std::ffi::c_void;

use app_system_base::{Error, Result};
use fuyu_system_capture::screen::{Display, Rect};

use super::{
    Camera, Picture, System,
    mac::{self, CGRect, rect_from_cg},
};
use patience::{Missed, Patience};
use permission::{allowed, allowed_or_ask};

const ON_SCREEN: u32 = 1;
const INCLUDING_WINDOW: u32 = 1 << 3;
const WITHOUT_DESKTOP: u32 = 1 << 4;
const IGNORE_FRAMING: u32 = 1;
const BEST_RESOLUTION: u32 = 1 << 3;
const RGBA_PREMULTIPLIED_BIG: u32 = 1 | (4 << 12);
const INT64: isize = 4;
const FLOAT64: isize = 6;
const MIN_WINDOW_SIDE: i32 = 8;
const PIN_LEVEL: i64 = 3;
const POPUP_LEVEL: i64 = 28;

static PATIENCE: Patience = Patience::new();

pub(super) type Ref = *const c_void;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGWindowNumber: Ref;
    static kCGWindowOwnerPID: Ref;
    static kCGWindowLayer: Ref;
    static kCGWindowBounds: Ref;
    static kCGWindowSharingState: Ref;
    static kCGWindowAlpha: Ref;
    static kCGWindowIsOnscreen: Ref;
    static kCGColorSpaceSRGB: Ref;
    static CGRectNull: CGRect;
    fn CGWindowListCreateImage(area: CGRect, list: u32, window: u32, image: u32) -> Ref;
    fn CGWindowListCopyWindowInfo(list: u32, window: u32) -> Ref;
    fn CGRectMakeWithDictionaryRepresentation(dictionary: Ref, rect: *mut CGRect) -> bool;
    fn CGImageGetWidth(image: Ref) -> usize;
    fn CGImageGetHeight(image: Ref) -> usize;
    fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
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
    fn CFRetain(object: Ref) -> Ref;
    fn CFRelease(object: Ref);
    fn CFGetTypeID(object: Ref) -> usize;
    fn CFArrayGetCount(array: Ref) -> isize;
    fn CFArrayGetValueAtIndex(array: Ref, index: isize) -> Ref;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
    fn CFNumberGetTypeID() -> usize;
    fn CFNumberGetValue(number: Ref, kind: isize, value: *mut c_void) -> u8;
    fn CFBooleanGetTypeID() -> usize;
    fn CFBooleanGetValue(boolean: Ref) -> u8;
}

pub(super) struct Owned(pub Ref);

impl Owned {
    pub fn retain(object: Ref) -> Option<Self> {
        (!object.is_null()).then(|| Self(unsafe { CFRetain(object) }))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

fn srgb_space() -> Owned {
    let name = unsafe { kCGColorSpaceSRGB };
    let named = if name.is_null() {
        std::ptr::null()
    } else {
        unsafe { CGColorSpaceCreateWithName(name) }
    };
    Owned(if named.is_null() {
        unsafe { CGColorSpaceCreateDeviceRGB() }
    } else {
        named
    })
}

pub(super) fn draw_cg_image(
    image: Ref,
    target: Option<(u32, u32)>,
    opaque: bool,
) -> Result<Picture> {
    if image.is_null() {
        return Err(Error::failed("the screen could not be read"));
    }
    let (raw_w, raw_h) = unsafe { (CGImageGetWidth(image), CGImageGetHeight(image)) };
    if raw_w == 0 || raw_h == 0 {
        return Err(Error::failed("the screen could not be read"));
    }
    let (width, height) = match target {
        Some((w, h)) if w > 0 && h > 0 => (w as usize, h as usize),
        _ => (raw_w, raw_h),
    };
    let width_u32 = u32::try_from(width).map_err(|_| Error::invalid("the rectangle is too large"))?;
    let height_u32 =
        u32::try_from(height).map_err(|_| Error::invalid("the rectangle is too large"))?;
    compose::check_size(width_u32, height_u32)?;
    if (width, height) == (raw_w, raw_h)
        && let Some(rgba) = straight::copy(image, width, height, opaque)
    {
        return Ok(Picture {
            width: width_u32,
            height: height_u32,
            rgba,
        });
    }
    let mut picture = Picture::blank(width_u32, height_u32);
    if opaque {
        compose::make_opaque(&mut picture.rgba);
    }
    let space = srgb_space();
    let context = Owned(unsafe {
        CGBitmapContextCreate(
            picture.rgba.as_mut_ptr().cast(),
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
    unsafe { CGContextDrawImage(context.0, whole, image) };
    drop(context);
    if opaque {
        compose::make_opaque(&mut picture.rgba);
    } else {
        compose::unpremultiply_rgba(&mut picture.rgba);
    }
    Ok(picture)
}

fn cg_capture_slice(area: Rect, size: (u32, u32)) -> Result<Picture> {
    let cg = CGRect {
        x: f64::from(area.x),
        y: f64::from(area.y),
        width: f64::from(area.width),
        height: f64::from(area.height),
    };
    let image = Owned(unsafe { CGWindowListCreateImage(cg, ON_SCREEN, 0, BEST_RESOLUTION) });
    draw_cg_image(image.0, Some(size), true)
}

pub(super) struct WindowEntry {
    pub id: u32,
    pub pid: i32,
    pub layer: i64,
    pub sharing: i64,
    pub alpha: f64,
    pub on_screen: bool,
    pub area: CGRect,
}

pub(super) fn number_i64(dictionary: Ref, key: Ref) -> Option<i64> {
    let value = unsafe { CFDictionaryGetValue(dictionary, key) };
    if value.is_null() || unsafe { CFGetTypeID(value) != CFNumberGetTypeID() } {
        return None;
    }
    let mut found = 0i64;
    (unsafe { CFNumberGetValue(value, INT64, (&raw mut found).cast()) } != 0).then_some(found)
}

pub(super) fn number_f64(dictionary: Ref, key: Ref) -> Option<f64> {
    let value = unsafe { CFDictionaryGetValue(dictionary, key) };
    if value.is_null() || unsafe { CFGetTypeID(value) != CFNumberGetTypeID() } {
        return None;
    }
    let mut found = 0.0f64;
    (unsafe { CFNumberGetValue(value, FLOAT64, (&raw mut found).cast()) } != 0).then_some(found)
}

fn boolean(dictionary: Ref, key: Ref) -> Option<bool> {
    let value = unsafe { CFDictionaryGetValue(dictionary, key) };
    if value.is_null() || unsafe { CFGetTypeID(value) != CFBooleanGetTypeID() } {
        return None;
    }
    Some(unsafe { CFBooleanGetValue(value) != 0 })
}

pub(super) fn window_entries(list: u32, window: u32) -> Vec<WindowEntry> {
    let array = Owned(unsafe { CGWindowListCopyWindowInfo(list, window) });
    if array.0.is_null() {
        return Vec::new();
    }
    let count = unsafe { CFArrayGetCount(array.0) };
    (0..count)
        .filter_map(|index| {
            let entry = unsafe { CFArrayGetValueAtIndex(array.0, index) };
            if entry.is_null() || unsafe { CFGetTypeID(entry) != CFDictionaryGetTypeID() } {
                return None;
            }
            let id = u32::try_from(number_i64(entry, unsafe { kCGWindowNumber })?).ok()?;
            let pid =
                i32::try_from(number_i64(entry, unsafe { kCGWindowOwnerPID }).unwrap_or(0)).ok()?;
            let layer = number_i64(entry, unsafe { kCGWindowLayer })?;
            let sharing = number_i64(entry, unsafe { kCGWindowSharingState }).unwrap_or(1);
            let alpha = number_f64(entry, unsafe { kCGWindowAlpha }).unwrap_or(1.0);
            let on_screen = boolean(entry, unsafe { kCGWindowIsOnscreen }).unwrap_or(false);
            let bounds = unsafe { CFDictionaryGetValue(entry, kCGWindowBounds) };
            let mut area = CGRect::default();
            let read = !bounds.is_null()
                && unsafe { CFGetTypeID(bounds) == CFDictionaryGetTypeID() }
                && unsafe { CGRectMakeWithDictionaryRepresentation(bounds, &mut area) };
            read.then_some(WindowEntry {
                id,
                pid,
                layer,
                sharing,
                alpha,
                on_screen,
                area,
            })
        })
        .collect()
}

fn is_private(entry: &WindowEntry, own: u32) -> bool {
    entry.sharing == 0 && u32::try_from(entry.pid) == Ok(own)
}

fn private_windows() -> Vec<u32> {
    let own = std::process::id();
    let all = window_entries(ON_SCREEN, 0);
    all.iter().filter(|entry| is_private(entry, own)).map(|entry| entry.id).collect()
}

fn pickable(entry: &WindowEntry, own: bool, displays: &[Display]) -> bool {
    let bounds = rect_from_cg(entry.area);
    let is_cover = || displays.iter().any(|display| display.bounds == bounds);
    let level = match entry.layer {
        0 => true,
        PIN_LEVEL => own,
        POPUP_LEVEL => own && !is_cover(),
        _ => false,
    };
    level
        && entry.sharing != 0
        && entry.alpha > 0.0
        && bounds.width >= MIN_WINDOW_SIDE
        && bounds.height >= MIN_WINDOW_SIDE
}

fn scale_for_window(bounds: Rect, displays: &[Display]) -> f64 {
    compose::best_scale(bounds, displays)
}

type Answer<T> = std::result::Result<T, Missed>;

fn or_older<T>(
    answer: Answer<T>,
    older: impl FnOnce() -> Result<T>,
) -> Result<T> {
    answer.or_else(|missed| match missed {
        Missed::NotHere => older(),
        Missed::Silent => Err(Error::timeout("the system's screen capture does not answer")),
        Missed::Failed(error) => Err(error),
    })
}

fn cg_capture_slices(plan: &compose::RegionPlan) -> Result<Vec<Picture>> {
    plan.slices
        .iter()
        .map(|slice| {
            let sampled = cg_capture_slice(slice.sample_rect, slice.native_pixels)?;
            compose::finish_slice(slice, sampled)
        })
        .collect()
}

fn finish_plans(
    plans: &[compose::RegionPlan],
    answer: Answer<Vec<Answer<Picture>>>,
    older: impl Fn(&compose::RegionPlan) -> Result<Vec<Picture>>,
) -> Vec<Result<Picture>> {
    let mut answer = answer.map(Vec::into_iter);
    plans
        .iter()
        .map(|plan| {
            let slices = match &mut answer {
                Ok(slices) => {
                    let own: Vec<_> = slices.take(plan.slices.len()).collect();
                    own.into_iter().collect()
                }
                Err(missed) => Err(missed.clone()),
            };
            let pictures = or_older(slices, || older(plan))?;
            let places = plan.slices.iter().map(|slice| slice.canvas_pos);
            compose::finish_region(plan, places.zip(pictures).collect())
        })
        .collect()
}

fn capture_planned(plans: &[compose::RegionPlan]) -> Vec<Result<Picture>> {
    let slices: Vec<_> = plans.iter().flat_map(|plan| plan.slices.iter().cloned()).collect();
    finish_plans(plans, sck::capture_slices(&PATIENCE, &slices), cg_capture_slices)
}

fn capture_each(
    planned: Vec<Result<compose::RegionPlan>>,
    allow: impl FnOnce() -> Result<()>,
    capture: impl FnOnce(&[compose::RegionPlan]) -> Vec<Result<Picture>>,
) -> Vec<Result<Picture>> {
    let mut plans = Vec::with_capacity(planned.len());
    let planned: Vec<Result<()>> = planned
        .into_iter()
        .map(|plan| plan.map(|plan| plans.push(plan)))
        .collect();
    let taken = if plans.is_empty() {
        Vec::new()
    } else {
        match allow() {
            Ok(()) => capture(&plans),
            Err(error) => plans.iter().map(|_| Err(error.clone())).collect(),
        }
    };
    let mut taken = taken.into_iter();
    planned
        .into_iter()
        .map(|plan| plan.and_then(|()| only(&mut taken)))
        .collect()
}

fn only(mut taken: impl Iterator<Item = Result<Picture>>) -> Result<Picture> {
    taken.next().unwrap_or_else(|| Err(Error::failed("the screen could not be read")))
}

fn capturable(window: &str) -> Result<(u32, Rect)> {
    let id: u32 = window.parse().map_err(|_| Error::invalid("not a window id"))?;
    if id == 0 {
        return Err(Error::gone("the window is closed"));
    }
    let entry = window_entries(INCLUDING_WINDOW, id)
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| Error::gone("the window is closed"))?;
    let bounds = rect_from_cg(entry.area);
    if bounds.width <= 0 || bounds.height <= 0 {
        return Err(Error::gone("the window is closed"));
    }
    if entry.sharing == 0 {
        return Err(Error::failed("this window cannot be captured"));
    }
    if !entry.on_screen {
        return Err(Error::failed("the window is minimized or hidden"));
    }
    allowed()?;
    Ok((id, bounds))
}

fn cg_capture_window(id: u32, bounds: Rect, framing: u32) -> Result<(Rect, Picture)> {
    let image = Owned(unsafe {
        CGWindowListCreateImage(
            CGRectNull,
            INCLUDING_WINDOW,
            id,
            framing | BEST_RESOLUTION,
        )
    });
    let picture = draw_cg_image(image.0, None, false)
        .map_err(|_| Error::failed("this window cannot be captured"))?;
    Ok((bounds, picture))
}

impl Camera for System {
    fn region(&self, area: Rect) -> Result<Picture> {
        let displays = mac::display_geometries();
        let plan = compose::plan_region(area, &displays)?;
        allowed()?;
        only(capture_planned(std::slice::from_ref(&plan)).into_iter())
    }

    fn display(&self, display: &Display) -> Result<Picture> {
        only(self.each_display(std::slice::from_ref(display)).into_iter())
    }

    fn each_display(&self, displays: &[Display]) -> Vec<Result<Picture>> {
        let planned = displays
            .iter()
            .map(|display| compose::plan_region(display.bounds, std::slice::from_ref(display)))
            .collect();
        capture_each(planned, allowed_or_ask, capture_planned)
    }

    fn window(&self, window: &str) -> Result<(Rect, Picture)> {
        let (id, bounds) = capturable(window)?;
        let displays = mac::display_geometries();
        let scale = scale_for_window(bounds, &displays);
        let answer = sck::capture_window(&PATIENCE, id, scale, bounds);
        or_older(answer, || cg_capture_window(id, bounds, IGNORE_FRAMING))
    }

    fn shadowed_window(&self, window: &str) -> Result<(Rect, Picture)> {
        let (id, bounds) = capturable(window)?;
        cg_capture_window(id, bounds, 0)
    }

    fn windows(&self) -> Result<Vec<(String, Rect)>> {
        let displays = mac::display_geometries();
        Ok(window_entries(ON_SCREEN | WITHOUT_DESKTOP, 0)
            .into_iter()
            .filter(|entry| {
                let own = u32::try_from(entry.pid) == Ok(std::process::id());
                pickable(entry, own, &displays)
            })
            .map(|entry| (entry.id.to_string(), rect_from_cg(entry.area)))
            .collect())
    }

    fn parts(&self, window: &str, limit: usize) -> Vec<Rect> {
        controls::parts(window, limit)
    }

    fn has_parts(&self, window: &str) -> bool {
        controls::has_parts(window)
    }
}
