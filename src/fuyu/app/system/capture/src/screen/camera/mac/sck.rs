use std::{
    ffi::{CStr, c_char, c_void},
    sync::{Mutex, PoisonError, mpsc},
    time::Duration,
};

use block2::RcBlock;
use fuyu_system_capture::screen::Rect;

use super::{
    Owned, Ref,
    compose::{self, SlicePlan},
    draw_cg_image,
};
use crate::screen::{
    Picture,
    mac::{CGRect, rect_from_cg},
};

const WAIT: Duration = Duration::from_secs(4);
const RESOLUTION_BEST: isize = 1;
const FRAMEWORK: &CStr =
    c"/System/Library/Frameworks/ScreenCaptureKit.framework/ScreenCaptureKit";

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
    if class(c"SCScreenshotManager").is_some() {
        return true;
    }
    let handle = unsafe { libc::dlopen(FRAMEWORK.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
    !handle.is_null() && class(c"SCScreenshotManager").is_some()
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

fn shareable_content() -> Option<Obj> {
    let cls = class(c"SCShareableContent")?;
    let selector =
        c"getShareableContentExcludingDesktopWindows:onScreenWindowsOnly:completionHandler:";
    if !responds(cls, selector) {
        return None;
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
    receiver.recv_timeout(WAIT).ok().flatten()
}

fn shoot_filter(filter: Id, config: Id, opaque: bool) -> Option<Picture> {
    let manager = class(c"SCScreenshotManager")?;
    let selector = c"captureImageWithFilter:configuration:completionHandler:";
    if !responds(manager, selector) {
        return None;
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
    let image = receiver.recv_timeout(WAIT).ok().flatten()?;
    draw_cg_image(image.0.0, None, opaque).ok()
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

pub(super) fn capture_slices(slices: &[SlicePlan]) -> Option<Vec<((u32, u32), Picture)>> {
    if !load_framework() {
        return None;
    }
    let _pool = Pool::enter();
    let content = shareable_content()?;
    let displays = send_id(content.0, c"displays");
    let array_cls = class(c"NSArray")?;
    let filter_cls = class(c"SCContentFilter")?;
    let empty = send_id(array_cls, c"array");
    if empty.is_null() {
        return None;
    }
    let init_display: unsafe extern "C" fn(Id, Id, Id, Id, Id) -> Id = unsafe { msg_send_fn() };
    let mut patches = Vec::with_capacity(slices.len());
    for slice in slices {
        let sc_display = find_in_array(displays, c"displayID", slice.display_id)?;
        let frame = send_rect(sc_display, c"frame");
        let allocated = send_id(filter_cls, c"alloc");
        let filter = Obj::owned(unsafe {
            init_display(
                allocated,
                sel(c"initWithDisplay:excludingApplications:exceptingWindows:"),
                sc_display,
                empty,
                empty,
            )
        })?;
        let config = make_config(slice.sample_pixels.0, slice.sample_pixels.1)?;
        let source = CGRect {
            x: f64::from(slice.sample_rect.x) - frame.x,
            y: f64::from(slice.sample_rect.y) - frame.y,
            width: f64::from(slice.sample_rect.width),
            height: f64::from(slice.sample_rect.height),
        };
        set_rect(config.0, c"setSourceRect:", source);
        let sampled = shoot_filter(filter.0, config.0, true)?;
        let cut = compose::crop_slice(slice, sampled).ok()?;
        patches.push((slice.canvas_pos, cut));
    }
    Some(patches)
}

pub(super) fn capture_window(window_id: u32, fallback_scale: f64) -> Option<(Option<Rect>, Picture)> {
    if !load_framework() {
        return None;
    }
    let _pool = Pool::enter();
    let content = shareable_content()?;
    let windows = send_id(content.0, c"windows");
    let sc_window = find_in_array(windows, c"windowID", window_id)?;
    let filter_cls = class(c"SCContentFilter")?;
    let init_window: unsafe extern "C" fn(Id, Id, Id) -> Id = unsafe { msg_send_fn() };
    let allocated = send_id(filter_cls, c"alloc");
    let filter = Obj::owned(unsafe {
        init_window(
            allocated,
            sel(c"initWithDesktopIndependentWindow:"),
            sc_window,
        )
    })?;
    let rect = send_rect(filter.0, c"contentRect");
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return None;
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
    let config = make_config(width, height)?;
    set_bool(config.0, c"setIgnoreShadowsSingleWindow:", true);
    let picture = shoot_filter(filter.0, config.0, false)?;
    let area = rect_from_cg(rect);
    let area = (area.width > 0 && area.height > 0).then_some(area);
    Some((area, picture))
}
