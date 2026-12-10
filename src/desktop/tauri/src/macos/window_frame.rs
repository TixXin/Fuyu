use std::time::Duration;

use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, MessageReceiver, Sel},
};
use objc2_app_kit::{NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

const FRAME_EPSILON: f64 = 0.5;

pub(crate) fn place_physical(
    window: &WebviewWindow,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<(), String> {
    window
        .set_size(PhysicalSize::new(
            u32::try_from(width.max(1)).unwrap_or(1),
            u32::try_from(height.max(1)).unwrap_or(1),
        ))
        .map_err(|error| error.to_string())?;
    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|error| error.to_string())
}

pub(crate) fn resize_to_logical(
    window: &WebviewWindow,
    wanted_width: f64,
    wanted_height: f64,
    min_width: f64,
    min_height: f64,
    screen_margin: f64,
    duration: Duration,
) -> Result<(), String> {
    let handle = window.clone();
    window
        .run_on_main_thread(move || {
            let Ok(raw) = handle.ns_window() else {
                return;
            };
            let Some(ns_window) = (unsafe { raw.cast::<NSWindow>().as_ref() }) else {
                return;
            };
            if ns_window.isMiniaturized()
                || ns_window.isZoomed()
                || ns_window.styleMask().contains(NSWindowStyleMask::FullScreen)
            {
                return;
            }
            let current = ns_window.frame();
            let visible = window_visible_frame(ns_window);
            let target = match visible {
                Some(visible) => fitted_cocoa_frame(
                    current,
                    visible,
                    (wanted_width, wanted_height),
                    (min_width, min_height),
                    screen_margin,
                ),
                None => {
                    let width = wanted_width.max(min_width);
                    let height = wanted_height.max(min_height);
                    let top = current.origin.y + current.size.height;
                    NSRect::new(
                        NSPoint::new(current.origin.x, top - height),
                        NSSize::new(width, height),
                    )
                }
            };
            if same_frame(current, target) {
                return;
            }
            if duration.is_zero() {
                ns_window.setFrame_display(target, true);
                return;
            }
            animate_cocoa_frame(ns_window, target, duration);
        })
        .map_err(|error| error.to_string())
}

fn window_visible_frame(ns_window: &NSWindow) -> Option<NSRect> {
    let screen: Option<Retained<AnyObject>> = unsafe { msg_send![ns_window, screen] };
    let screen = screen.or_else(|| {
        let cls = AnyClass::get(c"NSScreen")?;
        unsafe { msg_send![cls, mainScreen] }
    })?;
    let visible: NSRect = unsafe { msg_send![&*screen, visibleFrame] };
    Some(visible)
}

fn fitted_cocoa_frame(
    current: NSRect,
    visible: NSRect,
    (wanted_width, wanted_height): (f64, f64),
    (min_width, min_height): (f64, f64),
    screen_margin: f64,
) -> NSRect {
    let width = wanted_width
        .min(visible.size.width - screen_margin * 2.0)
        .max(min_width);
    let height = wanted_height
        .min(visible.size.height - screen_margin * 2.0)
        .max(min_height);
    let top = current.origin.y + current.size.height;
    let x = current
        .origin
        .x
        .min(visible.origin.x + visible.size.width - width)
        .max(visible.origin.x);
    let clamped_top = top
        .max(visible.origin.y + height)
        .min(visible.origin.y + visible.size.height);
    NSRect::new(
        NSPoint::new(x, clamped_top - height),
        NSSize::new(width, height),
    )
}

fn same_frame(a: NSRect, b: NSRect) -> bool {
    (a.origin.x - b.origin.x).abs() < FRAME_EPSILON
        && (a.origin.y - b.origin.y).abs() < FRAME_EPSILON
        && (a.size.width - b.size.width).abs() < FRAME_EPSILON
        && (a.size.height - b.size.height).abs() < FRAME_EPSILON
}

fn animate_cocoa_frame(ns_window: &NSWindow, target: NSRect, duration: Duration) {
    let Some(ctx_cls) = AnyClass::get(c"NSAnimationContext") else {
        ns_window.setFrame_display(target, true);
        return;
    };
    unsafe {
        let _: () = msg_send![ctx_cls, beginGrouping];
        let ctx: Option<Retained<AnyObject>> = msg_send![ctx_cls, currentContext];
        if let Some(ctx) = ctx {
            let _: () = msg_send![&*ctx, setDuration: duration.as_secs_f64()];
            if let Some(tf_cls) = AnyClass::get(c"CAMediaTimingFunction") {
                let raw_tf: *mut AnyObject = tf_cls.send_message(
                    Sel::register(c"functionWithControlPoints::::"),
                    (0.22_f32, 1.0_f32, 0.36_f32, 1.0_f32),
                );
                if let Some(tf) = Retained::retain_autoreleased(raw_tf) {
                    let _: () = msg_send![&*ctx, setTimingFunction: &*tf];
                }
            }
        }
        let animator: Option<Retained<NSWindow>> = msg_send![ns_window, animator];
        if let Some(animator) = animator {
            animator.setFrame_display(target, true);
        } else {
            ns_window.setFrame_display(target, true);
        }
        let _: () = msg_send![ctx_cls, endGrouping];
    }
}
