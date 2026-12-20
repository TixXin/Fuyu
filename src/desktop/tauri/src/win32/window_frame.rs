use std::{
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

use tauri::WebviewWindow;
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::{
        GetClientRect, GetWindowRect, SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
    },
};

use crate::settings_window::{
    bounds::{
        frame_insets, outer_rect_for_inner, plan_win32_resize_target, win32_settled_rect,
        work_area_tuple, ScreenMetrics,
    },
    Size,
};

const FRAME_STEP: Duration = Duration::from_millis(8);
static ANIMATION_TOKEN: AtomicU64 = AtomicU64::new(0);

pub(crate) fn place_initial(
    window: &WebviewWindow,
    physical: (i32, i32, i32, i32),
    _logical: (f64, f64, f64, f64),
) -> Result<(), String> {
    let hwnd = HWND(window.hwnd().map_err(|error| error.to_string())?.0);
    let initial = outer_rect_for_inner(physical, window_frame_insets(hwnd));
    apply_rect(hwnd, initial)?;
    if let Some(settled) = win32_settled_rect(
        physical,
        current_window_rect(hwnd),
        window_frame_insets(hwnd),
    ) {
        apply_rect(hwnd, settled)?;
    }
    Ok(())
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
    if window.is_minimized().unwrap_or(false)
        || window.is_maximized().unwrap_or(false)
        || window.is_fullscreen().unwrap_or(false)
    {
        return Ok(());
    }
    let hwnd = HWND(window.hwnd().map_err(|error| error.to_string())?.0);
    let current =
        current_window_rect(hwnd).ok_or_else(|| "Failed to read window rect.".to_string())?;
    let insets = window_frame_insets(hwnd);
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten())
        .map(|monitor| ScreenMetrics {
            work_area: work_area_tuple(&monitor),
            scale: monitor.scale_factor(),
        });
    let target = plan_win32_resize_target(
        current,
        insets,
        Size {
            width: wanted_width,
            height: wanted_height,
        },
        Size {
            width: min_width,
            height: min_height,
        },
        screen_margin,
        monitor,
        window.scale_factor().unwrap_or(1.0),
    );
    let token = ANIMATION_TOKEN.fetch_add(1, Ordering::SeqCst) + 1;
    if current == target {
        return Ok(());
    }
    if duration.is_zero() {
        return apply_rect(hwnd, target);
    }
    let raw_hwnd = hwnd.0 as isize;
    thread::spawn(move || {
        let started = Instant::now();
        loop {
            if ANIMATION_TOKEN.load(Ordering::SeqCst) != token {
                return;
            }
            let elapsed = started.elapsed();
            if elapsed >= duration {
                break;
            }
            let progress = ease_out_bezier(elapsed.as_secs_f64() / duration.as_secs_f64());
            let frame = (
                lerp(current.0, target.0, progress),
                lerp(current.1, target.1, progress),
                lerp(current.2, target.2, progress).max(1),
                lerp(current.3, target.3, progress).max(1),
            );
            let _ = apply_rect(HWND(raw_hwnd as *mut core::ffi::c_void), frame);
            thread::sleep(FRAME_STEP);
        }
        if ANIMATION_TOKEN.load(Ordering::SeqCst) == token {
            let _ = apply_rect(HWND(raw_hwnd as *mut core::ffi::c_void), target);
        }
    });
    Ok(())
}

fn current_window_rect(hwnd: HWND) -> Option<(i32, i32, i32, i32)> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    Some((
        rect.left,
        rect.top,
        (rect.right - rect.left).max(1),
        (rect.bottom - rect.top).max(1),
    ))
}

fn window_frame_insets(hwnd: HWND) -> (i32, i32) {
    let mut outer = RECT::default();
    let mut inner = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut outer) }.is_err()
        || unsafe { GetClientRect(hwnd, &mut inner) }.is_err()
    {
        return (0, 0);
    }
    frame_insets(
        (outer.right - outer.left, outer.bottom - outer.top),
        (inner.right - inner.left, inner.bottom - inner.top),
    )
}

fn apply_rect(hwnd: HWND, (x, y, width, height): (i32, i32, i32, i32)) -> Result<(), String> {
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            x,
            y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
    .map_err(|error| error.to_string())
}

fn lerp(from: i32, to: i32, progress: f64) -> i32 {
    (f64::from(from) + f64::from(to - from) * progress).round() as i32
}

fn ease_out_bezier(time: f64) -> f64 {
    let time = time.clamp(0.0, 1.0);
    let (x1, y1, x2, y2) = (0.22, 1.0, 0.36, 1.0);
    let sample = |u: f64, p1: f64, p2: f64| {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * p1 + 3.0 * inv * u * u * p2 + u * u * u
    };
    let slope = |u: f64, p1: f64, p2: f64| {
        let inv = 1.0 - u;
        3.0 * inv * inv * p1 + 6.0 * inv * u * (p2 - p1) + 3.0 * u * u * (1.0 - p2)
    };
    let mut u = time;
    for _ in 0..6 {
        let dx = sample(u, x1, x2) - time;
        let d = slope(u, x1, x2);
        if d.abs() < 1e-6 {
            break;
        }
        u = (u - dx / d).clamp(0.0, 1.0);
    }
    sample(u, y1, y2)
}
