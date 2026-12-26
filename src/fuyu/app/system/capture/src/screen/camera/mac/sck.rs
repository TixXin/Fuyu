use std::{
    ffi::{CStr, c_char, c_void},
    sync::{Mutex, OnceLock, PoisonError, mpsc},
    time::Instant,
};

use app_system_base::Error;
use block2::RcBlock;
use fuyu_system_capture::screen::Rect;

use super::{
    Owned, Ref,
    compose::{self, SlicePlan},
    draw_cg_image, private_windows,
    patience::{Missed, Patience},
};
use crate::screen::{
    Picture,
    mac::{CGRect, rect_from_cg},
};

const RESOLUTION_BEST: isize = 1;
const FRAMEWORK: &CStr =
    c"/System/Library/Frameworks/ScreenCaptureKit.framework/ScreenCaptureKit";

type Answer<T> = Result<T, Missed>;

pub(super) type Id = *mut c_void;

#[cfg(target_arch = "aarch64")]
type ObjcBool = bool;
#[cfg(not(target_arch = "aarch64"))]
type ObjcBool = i8;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: Ref;
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Id;
    fn objc_msgSend();
    #[cfg(target_arch = "x86_64")]
    fn objc_msgSend_stret();
    fn objc_retain(object: Id) -> Id;
    fn objc_release(object: Id);
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

struct Pool(*mut c_void);

impl Pool {
    fn enter() -> Self {
        Self(unsafe { objc_autoreleasePoolPush() })
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        unsafe { objc_autoreleasePoolPop(self.0) };
    }
}

struct Obj(Id);

unsafe impl Send for Obj {}

impl Obj {
    fn retain(object: Id) -> Option<Self> {
        (!object.is_null()).then(|| Self(unsafe { objc_retain(object) }))
    }

    fn owned(object: Id) -> Option<Self> {
        (!object.is_null()).then_some(Self(object))
    }
}

impl Drop for Obj {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { objc_release(self.0) };
        }
    }
}

struct SendImage(Owned);

unsafe impl Send for SendImage {}

pub(super) type ReplyBlock = RcBlock<dyn Fn(Id, Id)>;

pub(super) fn once_block<T: Send + 'static>(
    make: impl FnOnce(Id, Id) -> T + Send + 'static,
) -> (ReplyBlock, mpsc::Receiver<T>) {
    let (sender, receiver) = mpsc::sync_channel(1);
    let slot = Mutex::new(Some((sender, make)));
    let block = RcBlock::new(move |first: Id, second: Id| {
        let taken = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some((sender, make)) = taken {
            let _ = sender.send(make(first, second));
        }
    });
    (block, receiver)
}

fn flag(value: bool) -> ObjcBool {
    #[cfg(target_arch = "aarch64")]
    {
        value
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        i8::from(value)
    }
}

fn truthy(value: ObjcBool) -> bool {
    #[cfg(target_arch = "aarch64")]
    {
        value
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        value != 0
    }
}

fn sel(name: &CStr) -> Id {
    unsafe { sel_registerName(name.as_ptr()) }
}

unsafe fn msg_send_fn<F: Copy>() -> F {
    const { assert!(size_of::<F>() == size_of::<unsafe extern "C" fn()>()) };
    let ptr = objc_msgSend as unsafe extern "C" fn();
    unsafe { std::mem::transmute_copy::<unsafe extern "C" fn(), F>(&ptr) }
}

#[cfg(target_arch = "x86_64")]
unsafe fn msg_send_stret_fn<F: Copy>() -> F {
    const { assert!(size_of::<F>() == size_of::<unsafe extern "C" fn()>()) };
    let ptr = objc_msgSend_stret as unsafe extern "C" fn();
    unsafe { std::mem::transmute_copy::<unsafe extern "C" fn(), F>(&ptr) }
}

fn class(name: &CStr) -> Option<Id> {
    let found = unsafe { objc_getClass(name.as_ptr()) };
    (!found.is_null()).then_some(found)
}

fn load_framework() -> bool {
    static LOADED: OnceLock<bool> = OnceLock::new();
    *LOADED.get_or_init(|| {
        if class(c"SCScreenshotManager").is_some() {
            return true;
        }
        let handle = unsafe { libc::dlopen(FRAMEWORK.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
        if handle.is_null() {
            return false;
        }
        if class(c"SCScreenshotManager").is_some() {
            true
        } else {
            unsafe { libc::dlclose(handle) };
            false
        }
    })
}

#[cfg(test)]
fn instances_respond(target: Id, selector: &CStr) -> bool {
    if target.is_null() {
        return false;
    }
    let call: unsafe extern "C" fn(Id, Id, Id) -> ObjcBool = unsafe { msg_send_fn() };
    truthy(unsafe { call(target, sel(c"instancesRespondToSelector:"), sel(selector)) })
}

#[cfg(test)]
pub(super) fn selectors_available() -> bool {
    if !load_framework() {
        return false;
    }
    let Some(content) = class(c"SCShareableContent") else {
        return false;
    };
    let Some(manager) = class(c"SCScreenshotManager") else {
        return false;
    };
    let Some(filter) = class(c"SCContentFilter") else {
        return false;
    };
    let Some(config) = class(c"SCStreamConfiguration") else {
        return false;
    };
    let Some(display) = class(c"SCDisplay") else {
        return false;
    };
    let Some(window) = class(c"SCWindow") else {
        return false;
    };
    responds(
        content,
        c"getShareableContentExcludingDesktopWindows:onScreenWindowsOnly:completionHandler:",
    ) && responds(
        manager,
        c"captureImageWithFilter:configuration:completionHandler:",
    ) && instances_respond(content, c"displays")
        && instances_respond(content, c"windows")
        && instances_respond(display, c"displayID")
        && instances_respond(display, c"frame")
        && instances_respond(window, c"windowID")
        && instances_respond(window, c"frame")
        && instances_respond(
            filter,
            c"initWithDisplay:excludingApplications:exceptingWindows:",
        )
        && instances_respond(filter, c"initWithDisplay:excludingWindows:")
        && instances_respond(filter, c"initWithDesktopIndependentWindow:")
        && instances_respond(filter, c"contentRect")
        && instances_respond(filter, c"pointPixelScale")
        && instances_respond(config, c"setWidth:")
        && instances_respond(config, c"setHeight:")
        && instances_respond(config, c"setShowsCursor:")
        && instances_respond(config, c"setCaptureResolution:")
        && instances_respond(config, c"setColorSpaceName:")
        && instances_respond(config, c"setSourceRect:")
        && instances_respond(config, c"setIgnoreShadowsSingleWindow:")
}

fn responds(target: Id, selector: &CStr) -> bool {
    if target.is_null() {
        return false;
    }
    let call: unsafe extern "C" fn(Id, Id, Id) -> ObjcBool = unsafe { msg_send_fn() };
    truthy(unsafe { call(target, sel(c"respondsToSelector:"), sel(selector)) })
}

fn send_id(target: Id, name: &CStr) -> Id {
    let call: unsafe extern "C" fn(Id, Id) -> Id = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

fn send_usize(target: Id, name: &CStr) -> usize {
    let call: unsafe extern "C" fn(Id, Id) -> usize = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

fn send_at(target: Id, name: &CStr, index: usize) -> Id {
    let call: unsafe extern "C" fn(Id, Id, usize) -> Id = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name), index) }
}

fn send_u32(target: Id, name: &CStr) -> u32 {
    let call: unsafe extern "C" fn(Id, Id) -> u32 = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

fn send_f32(target: Id, name: &CStr) -> f32 {
    let call: unsafe extern "C" fn(Id, Id) -> f32 = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

fn set_usize(target: Id, name: &CStr, value: usize) {
    let call: unsafe extern "C" fn(Id, Id, usize) = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name), value) };
}

fn set_isize(target: Id, name: &CStr, value: isize) {
    if responds(target, name) {
        let call: unsafe extern "C" fn(Id, Id, isize) = unsafe { msg_send_fn() };
        unsafe { call(target, sel(name), value) };
    }
}

fn set_bool(target: Id, name: &CStr, value: bool) {
    if responds(target, name) {
        let call: unsafe extern "C" fn(Id, Id, ObjcBool) = unsafe { msg_send_fn() };
        unsafe { call(target, sel(name), flag(value)) };
    }
}

fn set_rect(target: Id, name: &CStr, value: CGRect) {
    let call: unsafe extern "C" fn(Id, Id, CGRect) = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name), value) };
}

fn set_ptr(target: Id, name: &CStr, value: Ref) {
    if !value.is_null() && responds(target, name) {
        let call: unsafe extern "C" fn(Id, Id, Ref) = unsafe { msg_send_fn() };
        unsafe { call(target, sel(name), value) };
    }
}

#[cfg(target_arch = "aarch64")]
fn send_rect(target: Id, name: &CStr) -> CGRect {
    let call: unsafe extern "C" fn(Id, Id) -> CGRect = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

#[cfg(target_arch = "x86_64")]
fn send_rect(target: Id, name: &CStr) -> CGRect {
    let mut out = CGRect::default();
    let call: unsafe extern "C" fn(*mut CGRect, Id, Id) = unsafe { msg_send_stret_fn() };
    unsafe { call(&raw mut out, target, sel(name)) };
    out
}

fn shareable_content(patience: &Patience, deadline: Instant) -> Answer<Obj> {
    let cls = class(c"SCShareableContent").ok_or(Missed::NotHere)?;
    let selector =
        c"getShareableContentExcludingDesktopWindows:onScreenWindowsOnly:completionHandler:";
    if !responds(cls, selector) {
        return Err(Missed::NotHere);
    }
    let (block, receiver) = once_block(|content: Id, _: Id| Obj::retain(content));
    let call: unsafe extern "C" fn(Id, Id, ObjcBool, ObjcBool, *const c_void) =
        unsafe { msg_send_fn() };
    unsafe {
        call(
            cls,
            sel(selector),
            flag(false),
            flag(true),
            RcBlock::as_ptr(&block).cast(),
        );
    }
    patience.wait(&receiver, deadline)
}

type Shooting = mpsc::Receiver<Option<SendImage>>;

fn shoot_filter(filter: Id, config: Id) -> Answer<Shooting> {
    let manager = class(c"SCScreenshotManager").ok_or(Missed::NotHere)?;
    let selector = c"captureImageWithFilter:configuration:completionHandler:";
    if !responds(manager, selector) {
        return Err(Missed::NotHere);
    }
    let (block, receiver) =
        once_block(|image: Id, _: Id| Owned::retain(image.cast_const()).map(SendImage));
    let call: unsafe extern "C" fn(Id, Id, Id, Id, *const c_void) = unsafe { msg_send_fn() };
    unsafe {
        call(
            manager,
            sel(selector),
            filter,
            config,
            RcBlock::as_ptr(&block).cast(),
        );
    }
    Ok(receiver)
}

fn make_config(width: u32, height: u32) -> Option<Obj> {
    let cls = class(c"SCStreamConfiguration")?;
    let config = Obj::owned(send_id(cls, c"new"))?;
    set_usize(config.0, c"setWidth:", width.max(1) as usize);
    set_usize(config.0, c"setHeight:", height.max(1) as usize);
    set_bool(config.0, c"setShowsCursor:", false);
    set_isize(config.0, c"setCaptureResolution:", RESOLUTION_BEST);
    set_ptr(config.0, c"setColorSpaceName:", unsafe { kCGColorSpaceSRGB });
    Some(config)
}

fn find_in_array(array: Id, id_sel: &CStr, wanted: u32) -> Option<Id> {
    if array.is_null() {
        return None;
    }
    let count = send_usize(array, c"count");
    for index in 0..count {
        let item = send_at(array, c"objectAtIndex:", index);
        if !item.is_null() && send_u32(item, id_sel) == wanted {
            return Some(item);
        }
    }
    None
}

pub(super) fn source_rect_in_display(sample: Rect, frame: CGRect) -> Option<CGRect> {
    if !frame.x.is_finite()
        || !frame.y.is_finite()
        || !frame.width.is_finite()
        || !frame.height.is_finite()
        || frame.width <= 0.0
        || frame.height <= 0.0
        || sample.width <= 0
        || sample.height <= 0
    {
        return None;
    }
    let left = (f64::from(sample.x) - frame.x).clamp(0.0, frame.width);
    let top = (f64::from(sample.y) - frame.y).clamp(0.0, frame.height);
    let right = (f64::from(sample.x) + f64::from(sample.width) - frame.x).clamp(left, frame.width);
    let bottom =
        (f64::from(sample.y) + f64::from(sample.height) - frame.y).clamp(top, frame.height);
    let width = right - left;
    let height = bottom - top;
    (width > 0.0 && height > 0.0).then_some(CGRect {
        x: left,
        y: top,
        width,
        height,
    })
}

pub(super) fn window_capture_area(
    window_frame: CGRect,
    content_rect: CGRect,
    fallback: Rect,
) -> Rect {
    let valid = |rect: CGRect| {
        rect.x.is_finite()
            && rect.y.is_finite()
            && rect.width.is_finite()
            && rect.height.is_finite()
            && rect.width > 0.0
            && rect.height > 0.0
    };
    let (origin_x, origin_y, default_w, default_h) = if valid(window_frame) {
        (
            window_frame.x,
            window_frame.y,
            window_frame.width,
            window_frame.height,
        )
    } else {
        (
            f64::from(fallback.x),
            f64::from(fallback.y),
            f64::from(fallback.width),
            f64::from(fallback.height),
        )
    };
    let (width, height) = if valid(content_rect) {
        (content_rect.width, content_rect.height)
    } else {
        (default_w, default_h)
    };
    let area = rect_from_cg(CGRect {
        x: origin_x,
        y: origin_y,
        width,
        height,
    });
    if area.width > 0 && area.height > 0 {
        area
    } else {
        fallback
    }
}

fn unread() -> Missed {
    Error::failed("the screen could not be read").into()
}

fn hidden() -> Missed {
    Error::failed("this window cannot be captured").into()
}

fn listed(windows: Id, wanted: &[u32]) -> Option<Obj> {
    let list = Obj::owned(send_id(class(c"NSMutableArray")?, c"new"))?;
    let add: unsafe extern "C" fn(Id, Id, Id) = unsafe { msg_send_fn() };
    for id in wanted {
        if let Some(window) = find_in_array(windows, c"windowID", *id) {
            unsafe { add(list.0, sel(c"addObject:"), window) };
        }
    }
    Some(list)
}

fn whole_display(display: Id, left_out: &Obj) -> Option<Obj> {
    let allocated = send_id(class(c"SCContentFilter")?, c"alloc");
    if send_usize(left_out.0, c"count") == 0 {
        let init: unsafe extern "C" fn(Id, Id, Id, Id, Id) -> Id = unsafe { msg_send_fn() };
        let selector = sel(c"initWithDisplay:excludingApplications:exceptingWindows:");
        return Obj::owned(unsafe { init(allocated, selector, display, left_out.0, left_out.0) });
    }
    let init: unsafe extern "C" fn(Id, Id, Id, Id) -> Id = unsafe { msg_send_fn() };
    let selector = sel(c"initWithDisplay:excludingWindows:");
    Obj::owned(unsafe { init(allocated, selector, display, left_out.0) })
}

fn shoot_slice(displays: Id, left_out: &Obj, slice: &SlicePlan) -> Answer<(Shooting, [Obj; 2])> {
    let sc_display = find_in_array(displays, c"displayID", slice.display_id).ok_or_else(unread)?;
    let frame = send_rect(sc_display, c"frame");
    let source = source_rect_in_display(slice.sample_rect, frame).ok_or_else(unread)?;
    let filter = whole_display(sc_display, left_out).ok_or_else(unread)?;
    let config =
        make_config(slice.native_pixels.0, slice.native_pixels.1).ok_or(Missed::NotHere)?;
    set_rect(config.0, c"setSourceRect:", source);
    let shooting = shoot_filter(filter.0, config.0)?;
    Ok((shooting, [filter, config]))
}

pub(super) fn capture_slices(
    patience: &Patience,
    slices: &[SlicePlan],
) -> Answer<Vec<Answer<Picture>>> {
    if !load_framework() {
        return Err(Missed::NotHere);
    }
    let deadline = patience.begin(Instant::now())?;
    let _pool = Pool::enter();
    let content = shareable_content(patience, deadline)?;
    let displays = send_id(content.0, c"displays");
    let left_out = listed(send_id(content.0, c"windows"), &private_windows()).ok_or_else(unread)?;
    let mut held = Vec::with_capacity(slices.len());
    let shooting = slices
        .iter()
        .map(|slice| {
            let (shooting, objects) = shoot_slice(displays, &left_out, slice)?;
            held.push(objects);
            Ok(shooting)
        })
        .collect();
    let pictures = patience.gather(shooting, deadline, |index, image| {
        let _pool = Pool::enter();
        let slice = &slices[index];
        let sampled = draw_cg_image(image.0.0, Some(slice.native_pixels), true)?;
        Ok(compose::finish_slice(slice, sampled)?)
    });
    drop(held);
    Ok(pictures)
}

pub(super) fn capture_window(
    patience: &Patience,
    window_id: u32,
    fallback_scale: f64,
    fallback_bounds: Rect,
) -> Answer<(Rect, Picture)> {
    if !load_framework() {
        return Err(Missed::NotHere);
    }
    let deadline = patience.begin(Instant::now())?;
    let _pool = Pool::enter();
    let content = shareable_content(patience, deadline)?;
    let windows = send_id(content.0, c"windows");
    let sc_window = find_in_array(windows, c"windowID", window_id).ok_or_else(hidden)?;
    let window_frame = send_rect(sc_window, c"frame");
    let filter_cls = class(c"SCContentFilter").ok_or(Missed::NotHere)?;
    let init_window: unsafe extern "C" fn(Id, Id, Id) -> Id = unsafe { msg_send_fn() };
    let allocated = send_id(filter_cls, c"alloc");
    let filter = Obj::owned(unsafe {
        init_window(
            allocated,
            sel(c"initWithDesktopIndependentWindow:"),
            sc_window,
        )
    })
    .ok_or_else(hidden)?;
    let rect = if responds(filter.0, c"contentRect") {
        send_rect(filter.0, c"contentRect")
    } else {
        window_frame
    };
    if !rect.width.is_finite() || !rect.height.is_finite() || rect.width <= 0.0 || rect.height <= 0.0
    {
        return Err(hidden());
    }
    let filter_scale = if responds(filter.0, c"pointPixelScale") {
        f64::from(send_f32(filter.0, c"pointPixelScale"))
    } else {
        0.0
    };
    let scale = if filter_scale.is_finite() && filter_scale >= 1.0 {
        filter_scale
    } else {
        fallback_scale.max(1.0)
    };
    let width = (rect.width * scale).round().max(1.0) as u32;
    let height = (rect.height * scale).round().max(1.0) as u32;
    compose::check_size(width, height)?;
    let config = make_config(width, height).ok_or(Missed::NotHere)?;
    set_bool(config.0, c"setIgnoreShadowsSingleWindow:", true);
    let shooting = shoot_filter(filter.0, config.0)?;
    let image = patience.wait(&shooting, deadline)?;
    let picture = draw_cg_image(image.0.0, None, false)?;
    let area = window_capture_area(window_frame, rect, fallback_bounds);
    Ok((area, picture))
}
