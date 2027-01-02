use std::{ffi::c_void, ptr::null_mut, time::Duration};

use app_system_base::{Error, Result};
use fuyu_system_capture::screen::Rect;

use super::objc::{
    CFArrayGetCount, CFArrayGetValueAtIndex, CFBooleanGetTypeID, CFBooleanGetValue,
    CFDictionaryGetTypeID, CFDictionaryGetValue, CFGetTypeID, CFNumberGetTypeID, CFNumberGetValue,
    CGDisplayCopyDisplayMode, CGDisplayModeGetPixelWidth, CGDisplayModeGetWidth,
    CGDisplayModeRelease, CGRect, CGRectMakeWithDictionaryRepresentation,
    CGWindowListCopyWindowInfo, CfOwned, Id, Obj, ObjcBool, Ref, class, error_text, flag,
    instances_respond, kCGWindowBounds, kCGWindowIsOnscreen, kCGWindowNumber, kCGWindowOwnerPID,
    kCGWindowSharingState, msg_send_fn, once_two, responds, sel, send_at, send_f32, send_id,
    send_rect, send_u32, send_usize,
};
use crate::record::format::fit;

const CF_NUMBER_SINT64: isize = 4;
const CG_LIST_ON_SCREEN: u32 = 1;
const CG_LIST_INCLUDING_WINDOW: u32 = 1 << 3;

pub(super) struct FilterPlan {
    pub filter: Obj,
    pub source_rect: Option<CGRect>,
    pub output: (u32, u32),
}

pub(super) fn fetch_shareable_content(wait: Duration) -> Result<Obj> {
    let cls = class(c"SCShareableContent")
        .ok_or_else(|| Error::unsupported("SCShareableContent is unavailable"))?;
    let (block, rx) = once_two(|content: Id, error: Id| {
        if !content.is_null() {
            Ok(Obj::retain(content).unwrap())
        } else {
            Err(error_text(error))
        }
    });
    let call: unsafe extern "C-unwind" fn(Id, Id, ObjcBool, ObjcBool, *const c_void) =
        unsafe { msg_send_fn() };
    unsafe {
        call(
            cls,
            sel(c"getShareableContentExcludingDesktopWindows:onScreenWindowsOnly:completionHandler:"),
            flag(false),
            flag(true),
            block2::RcBlock::as_ptr(&block).cast(),
        );
    }
    match rx.recv_timeout(wait) {
        Ok(Ok(content)) => Ok(content),
        Ok(Err(msg)) => Err(Error::failed(format!("cannot list screens: {msg}"))),
        Err(_) => Err(Error::timeout("ScreenCaptureKit did not answer in time")),
    }
}

fn display_scale(display_id: u32) -> f64 {
    let mode = unsafe { CGDisplayCopyDisplayMode(display_id) };
    if mode.is_null() {
        return 1.0;
    }
    let pixels = unsafe { CGDisplayModeGetPixelWidth(mode) };
    let points = unsafe { CGDisplayModeGetWidth(mode) };
    unsafe { CGDisplayModeRelease(mode) };
    if pixels == 0 || points == 0 {
        1.0
    } else {
        (pixels as f64 / points as f64).max(1.0)
    }
}

pub(super) fn cf_i64(dict: Ref, key: Ref) -> Option<i64> {
    let val = unsafe { CFDictionaryGetValue(dict, key) };
    if val.is_null() || unsafe { CFGetTypeID(val) != CFNumberGetTypeID() } {
        return None;
    }
    let mut out = 0i64;
    (unsafe { CFNumberGetValue(val, CF_NUMBER_SINT64, (&raw mut out).cast()) } != 0).then_some(out)
}

fn cf_bool(dict: Ref, key: Ref) -> Option<bool> {
    let val = unsafe { CFDictionaryGetValue(dict, key) };
    if val.is_null() || unsafe { CFGetTypeID(val) != CFBooleanGetTypeID() } {
        return None;
    }
    Some(unsafe { CFBooleanGetValue(val) != 0 })
}

fn own_private_window_ids() -> Vec<u32> {
    let own_pid = std::process::id();
    let Some(array) =
        CfOwned::from_create(unsafe { CGWindowListCopyWindowInfo(CG_LIST_ON_SCREEN, 0) })
    else {
        return Vec::new();
    };
    let count = unsafe { CFArrayGetCount(array.0) };
    let mut out = Vec::new();
    for idx in 0..count {
        let entry = unsafe { CFArrayGetValueAtIndex(array.0, idx) };
        if entry.is_null() || unsafe { CFGetTypeID(entry) != CFDictionaryGetTypeID() } {
            continue;
        }
        let pid = cf_i64(entry, unsafe { kCGWindowOwnerPID }).unwrap_or(0);
        let sharing = cf_i64(entry, unsafe { kCGWindowSharingState }).unwrap_or(1);
        if sharing == 0
            && u32::try_from(pid).ok() == Some(own_pid)
            && let Some(id) =
                cf_i64(entry, unsafe { kCGWindowNumber }).and_then(|v| u32::try_from(v).ok())
        {
            out.push(id);
        }
    }
    out
}

fn check_window_capturable(window_id: u32) -> Result<CGRect> {
    if window_id == 0 {
        return Err(Error::gone("the window is closed"));
    }
    let array = CfOwned::from_create(unsafe {
        CGWindowListCopyWindowInfo(CG_LIST_INCLUDING_WINDOW, window_id)
    })
    .ok_or_else(|| Error::gone("the window is closed"))?;
    let count = unsafe { CFArrayGetCount(array.0) };
    for idx in 0..count {
        let entry = unsafe { CFArrayGetValueAtIndex(array.0, idx) };
        if entry.is_null() || unsafe { CFGetTypeID(entry) != CFDictionaryGetTypeID() } {
            continue;
        }
        let Some(found_id) =
            cf_i64(entry, unsafe { kCGWindowNumber }).and_then(|v| u32::try_from(v).ok())
        else {
            continue;
        };
        if found_id != window_id {
            continue;
        }
        if cf_i64(entry, unsafe { kCGWindowSharingState }).unwrap_or(1) == 0 {
            return Err(Error::failed("this window forbids screen capture"));
        }
        if !cf_bool(entry, unsafe { kCGWindowIsOnscreen }).unwrap_or(false) {
            return Err(Error::failed("the window is minimized or hidden"));
        }
        let bounds_dict = unsafe { CFDictionaryGetValue(entry, kCGWindowBounds) };
        let mut area = CGRect::default();
        if bounds_dict.is_null()
            || unsafe { CFGetTypeID(bounds_dict) != CFDictionaryGetTypeID() }
            || !unsafe { CGRectMakeWithDictionaryRepresentation(bounds_dict, &mut area) }
            || area.width < 2.0
            || area.height < 2.0
        {
            return Err(Error::gone("the window is closed"));
        }
        return Ok(area);
    }
    Err(Error::gone("the window is closed"))
}

pub(super) fn plan_region_filter(content: &Obj, area: Rect) -> Result<FilterPlan> {
    let centre_x = f64::from(area.x) + f64::from(area.width) / 2.0;
    let centre_y = f64::from(area.y) + f64::from(area.height) / 2.0;
    let displays = send_id(content.0, c"displays");
    let count = if displays.is_null() {
        0
    } else {
        send_usize(displays, c"count")
    };
    let mut chosen: Option<(Id, CGRect)> = None;
    for idx in 0..count {
        let disp = send_at(displays, c"objectAtIndex:", idx);
        if disp.is_null() {
            continue;
        }
        let frame = send_rect(disp, c"frame");
        if centre_x >= frame.x
            && centre_x < frame.x + frame.width
            && centre_y >= frame.y
            && centre_y < frame.y + frame.height
        {
            chosen = Some((disp, frame));
            break;
        }
    }
    let (sc_display, frame) =
        chosen.ok_or_else(|| Error::not_found("the region is not on any display"))?;
    let left = (f64::from(area.x) - frame.x).clamp(0.0, frame.width);
    let top = (f64::from(area.y) - frame.y).clamp(0.0, frame.height);
    let right = (f64::from(area.x) + f64::from(area.width) - frame.x).clamp(left, frame.width);
    let bottom = (f64::from(area.y) + f64::from(area.height) - frame.y).clamp(top, frame.height);
    let rel_w = right - left;
    let rel_h = bottom - top;
    if rel_w < 2.0 || rel_h < 2.0 {
        return Err(Error::invalid(
            "the region inside the display is too small to record",
        ));
    }
    let scale = display_scale(send_u32(sc_display, c"displayID"));
    let out_pixels = fit(
        (rel_w * scale).round().max(2.0) as u32,
        (rel_h * scale).round().max(2.0) as u32,
    );

    let private_ids = own_private_window_ids();
    let arr_cls = class(c"NSMutableArray").ok_or_else(|| Error::failed("missing NSMutableArray"))?;
    let excluded = Obj::owned(send_id(arr_cls, c"new"))
        .ok_or_else(|| Error::failed("cannot allocate array"))?;
    if !private_ids.is_empty() {
        let windows = send_id(content.0, c"windows");
        let win_count = if windows.is_null() {
            0
        } else {
            send_usize(windows, c"count")
        };
        let add_fn: unsafe extern "C-unwind" fn(Id, Id, Id) = unsafe { msg_send_fn() };
        for idx in 0..win_count {
            let w = send_at(windows, c"objectAtIndex:", idx);
            if !w.is_null() && private_ids.contains(&send_u32(w, c"windowID")) {
                unsafe { add_fn(excluded.0, sel(c"addObject:"), w) };
            }
        }
    }

    let filter_cls = class(c"SCContentFilter").unwrap();
    let allocated = send_id(filter_cls, c"alloc");
    let filter = if send_usize(excluded.0, c"count") > 0
        && instances_respond(filter_cls, c"initWithDisplay:excludingWindows:")
    {
        let init_fn: unsafe extern "C-unwind" fn(Id, Id, Id, Id) -> Id = unsafe { msg_send_fn() };
        Obj::owned(unsafe {
            init_fn(
                allocated,
                sel(c"initWithDisplay:excludingWindows:"),
                sc_display,
                excluded.0,
            )
        })
    } else {
        let init_fn: unsafe extern "C-unwind" fn(Id, Id, Id, Id, Id) -> Id = unsafe { msg_send_fn() };
        Obj::owned(unsafe {
            init_fn(
                allocated,
                sel(c"initWithDisplay:excludingApplications:exceptingWindows:"),
                sc_display,
                excluded.0,
                excluded.0,
            )
        })
    }
    .ok_or_else(|| Error::failed("cannot initialize display SCContentFilter"))?;

    Ok(FilterPlan {
        filter,
        source_rect: Some(CGRect {
            x: left,
            y: top,
            width: rel_w,
            height: rel_h,
        }),
        output: out_pixels,
    })
}

pub(super) fn plan_window_filter(content: &Obj, window_str: &str) -> Result<FilterPlan> {
    let window_id: u32 = window_str
        .parse()
        .map_err(|_| Error::invalid("not a valid window id"))?;
    let cg_bounds = check_window_capturable(window_id)?;
    let windows = send_id(content.0, c"windows");
    let count = if windows.is_null() {
        0
    } else {
        send_usize(windows, c"count")
    };
    let mut sc_window: Id = null_mut();
    for idx in 0..count {
        let w = send_at(windows, c"objectAtIndex:", idx);
        if !w.is_null() && send_u32(w, c"windowID") == window_id {
            sc_window = w;
            break;
        }
    }
    if sc_window.is_null() {
        return Err(Error::failed("this window cannot be captured"));
    }

    let filter_cls = class(c"SCContentFilter").unwrap();
    let init_fn: unsafe extern "C-unwind" fn(Id, Id, Id) -> Id = unsafe { msg_send_fn() };
    let filter = Obj::owned(unsafe {
        init_fn(
            send_id(filter_cls, c"alloc"),
            sel(c"initWithDesktopIndependentWindow:"),
            sc_window,
        )
    })
    .ok_or_else(|| Error::failed("cannot initialize window SCContentFilter"))?;

    let content_rect = if responds(filter.0, c"contentRect") {
        let r = send_rect(filter.0, c"contentRect");
        if r.width > 0.0 && r.height > 0.0 {
            r
        } else {
            cg_bounds
        }
    } else {
        cg_bounds
    };
    let scale = if responds(filter.0, c"pointPixelScale") {
        let s = f64::from(send_f32(filter.0, c"pointPixelScale"));
        if s.is_finite() && s >= 1.0 {
            s
        } else {
            2.0
        }
    } else {
        2.0
    };
    let output = fit(
        (content_rect.width * scale).round().max(2.0) as u32,
        (content_rect.height * scale).round().max(2.0) as u32,
    );
    Ok(FilterPlan {
        filter,
        source_rect: None,
        output,
    })
}
