use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock, PoisonError,
    },
    thread,
    time::Duration,
};

use tauri::{AppHandle, Manager};

pub(crate) use fuyu_kernel::plugin_kernel::plugin_windows::hit_test::{
    point_in_interactive_rects, resolve_window_position, DisplayWorkArea, InteractiveRect,
    MAX_OPACITY,
};

use crate::island::screen;

const ACTIVE_POLL_MS: u64 = 24;
const IDLE_POLL_MS: u64 = 48;

#[derive(Clone)]
struct HitTestTarget {
    rects: Vec<InteractiveRect>,
    last_pass_through: Option<bool>,
}

static TARGETS: OnceLock<Mutex<BTreeMap<String, HitTestTarget>>> = OnceLock::new();
static WORKER_RUNNING: AtomicBool = AtomicBool::new(false);

fn targets() -> &'static Mutex<BTreeMap<String, HitTestTarget>> {
    TARGETS.get_or_init(|| Mutex::new(BTreeMap::new()))
}

pub(in crate::plugin_kernel) fn sync_target(app: &AppHandle, label: &str, rects: Vec<InteractiveRect>) {
    if rects.is_empty() {
        remove_target(label);
        return;
    }
    {
        let mut guard = targets().lock().unwrap_or_else(PoisonError::into_inner);
        guard.insert(
            label.to_owned(),
            HitTestTarget {
                rects,
                last_pass_through: None,
            },
        );
    }
    ensure_worker(app);
}

pub(in crate::plugin_kernel) fn remove_target(label: &str) {
    let mut guard = targets().lock().unwrap_or_else(PoisonError::into_inner);
    guard.remove(label);
}

pub(super) fn clear_all() {
    let mut guard = targets().lock().unwrap_or_else(PoisonError::into_inner);
    guard.clear();
}

#[cfg(test)]
pub(super) fn active_target_count() -> usize {
    targets().lock().unwrap_or_else(PoisonError::into_inner).len()
}

fn poll_once(app: &AppHandle, snapshot: &[(String, HitTestTarget)]) -> bool {
    let cursor = screen::cursor_position();
    let mut any_hit = false;
    let mut stale = Vec::new();
    let mut updates = Vec::new();
    for (label, target) in snapshot {
        let Some(window) = app.get_webview_window(label) else {
            stale.push(label.clone());
            continue;
        };
        let hit = match (cursor, screen::window_position(&window), screen::window_scale(&window)) {
            (Some((cx, cy)), Ok(origin), Ok(scale)) => {
                point_in_interactive_rects(f64::from(origin.x), f64::from(origin.y), scale, &target.rects, cx, cy)
            }
            _ => false,
        };
        if hit {
            any_hit = true;
        }
        let pass_through = !hit;
        if target.last_pass_through != Some(pass_through) && window.set_ignore_cursor_events(pass_through).is_ok() {
            super::pointer::recheck(&window);
            updates.push((label.clone(), pass_through));
        }
    }
    if !stale.is_empty() || !updates.is_empty() {
        let mut guard = targets().lock().unwrap_or_else(PoisonError::into_inner);
        for label in stale {
            guard.remove(&label);
        }
        for (label, pass_through) in updates {
            if let Some(entry) = guard.get_mut(&label) {
                entry.last_pass_through = Some(pass_through);
            }
        }
    }
    any_hit
}

fn ensure_worker(app: &AppHandle) {
    if WORKER_RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let handle = app.clone();
    let spawned = thread::Builder::new().name("plugin-window-hit-test".into()).spawn(move || {
        loop {
            let snapshot: Vec<(String, HitTestTarget)> = {
                let guard = targets().lock().unwrap_or_else(PoisonError::into_inner);
                if guard.is_empty() {
                    WORKER_RUNNING.store(false, Ordering::SeqCst);
                    break;
                }
                guard.iter().map(|(label, target)| (label.clone(), target.clone())).collect()
            };
            #[cfg(target_os = "macos")]
            let any_hit = objc2::rc::autoreleasepool(|_| poll_once(&handle, &snapshot));
            #[cfg(not(target_os = "macos"))]
            let any_hit = poll_once(&handle, &snapshot);
            thread::sleep(Duration::from_millis(if any_hit { ACTIVE_POLL_MS } else { IDLE_POLL_MS }));
        }
        let has_more = !targets().lock().unwrap_or_else(PoisonError::into_inner).is_empty();
        if has_more {
            ensure_worker(&handle);
        }
    });
    if spawned.is_err() {
        WORKER_RUNNING.store(false, Ordering::SeqCst);
    }
}
