use std::sync::{Mutex, PoisonError};

use fuyu_kernel::dev_lane::beside::{is_stage, steps_aside, Installed, Rect};
use tauri::WebviewWindow;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Stage {
    centred: Rect,
    logical_width: f64,
}

struct Seen {
    stage: Option<Stage>,
    installed: Option<Installed>,
}

static SEEN: Mutex<Seen> = Mutex::new(Seen { stage: None, installed: None });

pub(super) fn decide(centred: Rect, scale: f64) -> bool {
    let logical_width = if scale > 0.0 { f64::from(centred.width) / scale } else { f64::from(centred.width) };
    let stage = Stage { centred, logical_width };
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    seen.stage = Some(stage);
    let installed = seen.installed.get_or_insert_with(|| look(logical_width)).clone();
    steps_aside(&installed, &centred)
}

pub(super) fn poll(window: &WebviewWindow) {
    let Some(stage) = SEEN.lock().unwrap_or_else(PoisonError::into_inner).stage else {
        return;
    };
    let installed = look(stage.logical_width);
    let changed = {
        let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        let before = seen.installed.as_ref().map(|old| steps_aside(old, &stage.centred));
        seen.installed = Some(installed.clone());
        before != Some(steps_aside(&installed, &stage.centred))
    };
    if changed {
        if let Err(error) = crate::island::refit(window) {
            eprintln!("Failed to move the development island beside the installed one: {error}");
        }
    }
}

fn look(logical_width: f64) -> Installed {
    if !installed_running() {
        return Installed::Absent;
    }
    let Some(pid) = crate::home_dir::installed_island_pid() else {
        return Installed::Hidden;
    };
    let stages: Vec<Rect> = shown_windows(pid)
        .into_iter()
        .filter(|(rect, scale)| is_stage(rect.width, *scale, logical_width))
        .map(|(rect, _)| rect)
        .collect();
    if stages.is_empty() {
        Installed::Hidden
    } else {
        Installed::Shown(stages)
    }
}

#[cfg(target_os = "windows")]
fn installed_running() -> bool {
    crate::win32::sibling_island::mutex_exists(&format!("{}-sim", crate::rename_migration::NEW_IDENTIFIER))
}

#[cfg(target_os = "macos")]
fn installed_running() -> bool {
    let socket = format!("/tmp/{}_si.sock", crate::rename_migration::NEW_IDENTIFIER.replace(['.', '-'], "_"));
    std::path::Path::new(&socket).exists() && crate::home_dir::installed_island_pid().is_some()
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn installed_running() -> bool {
    false
}

#[cfg(target_os = "windows")]
fn shown_windows(pid: u32) -> Vec<(Rect, f64)> {
    crate::win32::sibling_island::shown_windows_of(pid)
        .into_iter()
        .map(|window| (Rect { left: window.left, top: window.top, width: window.width, height: window.height }, window.scale))
        .collect()
}

#[cfg(target_os = "macos")]
fn shown_windows(pid: u32) -> Vec<(Rect, f64)> {
    crate::macos::sibling_island::shown_windows_of(pid)
        .into_iter()
        .map(|area| {
            let rect = Rect { left: area.x.round() as i32, top: area.y.round() as i32, width: area.width.round() as i32, height: area.height.round() as i32 };
            (rect, 1.0)
        })
        .collect()
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn shown_windows(_pid: u32) -> Vec<(Rect, f64)> {
    Vec::new()
}
