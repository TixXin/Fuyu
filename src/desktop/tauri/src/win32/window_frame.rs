use std::{
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

use tauri::WebviewWindow;
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::{
        GetWindowRect, SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
    },
};

const FRAME_STEP: Duration = Duration::from_millis(8);
static ANIMATION_TOKEN: AtomicU64 = AtomicU64::new(0);

pub(crate) fn place_initial(
    window: &WebviewWindow,
    (x, y, width, height): (i32, i32, i32, i32),
    _logical: (f64, f64, f64, f64),
) -> Result<(), String> {
    let hwnd = HWND(window.hwnd().map_err(|error| error.to_string())?.0);
    apply_rect(hwnd, (x, y, width.max(1), height.max(1)))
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
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.map_err(|error| error.to_string())?;
    let current = (
        rect.left,
        rect.top,
        (rect.right - rect.left).max(1),
        (rect.bottom - rect.top).max(1),
    );
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten());
    let target = match monitor {
        Some(monitor) => {
            let scale = monitor.scale_factor();
            let work = monitor.work_area();
            let usable_w = f64::from(work.size.width) / scale;
            let usable_h = f64::from(work.size.height) / scale;
            let logical_w = wanted_width.min(usable_w - screen_margin * 2.0).max(min_width);
            let logical_h = wanted_height.min(usable_h - screen_margin * 2.0).max(min_height);
            let width = (logical_w * scale).round().max(1.0) as i32;
            let height = (logical_h * scale).round().max(1.0) as i32;
            let right = work
                .position
                .x
                .saturating_add(i32::try_from(work.size.width).unwrap_or(i32::MAX));
            let bottom = work
                .position
                .y
                .saturating_add(i32::try_from(work.size.height).unwrap_or(i32::MAX));
            let x = current.0.min(right.saturating_sub(width)).max(work.position.x);
            let y = current.1.min(bottom.saturating_sub(height)).max(work.position.y);
            (x, y, width, height)
        }
        None => {
            let scale = window.scale_factor().unwrap_or(1.0);
            let width = (wanted_width.max(min_width) * scale).round().max(1.0) as i32;
            let height = (wanted_height.max(min_height) * scale).round().max(1.0) as i32;
            (current.0, current.1, width, height)
        }
    };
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
