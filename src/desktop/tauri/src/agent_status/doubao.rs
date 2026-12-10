use std::{
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use super::harness::{Harness, ScanRoots};
use super::session_host::SessionHost;
use super::session_scan::TITLE_FROM_AGENT;
use super::sessions::AgentSessionSummary;
use super::title::display_title;
use super::window_focus::FocusedWindow;

pub(super) const PROVIDER: &str = "doubao";
pub(super) const APP: &str = "doubao";
#[cfg(any(windows, test))]
const EXES: [&str; 2] = ["Doubao.exe", "doubao"];
const TITLE_SUFFIXES: [&str; 4] = [" - 豆包", " — 豆包", " - Doubao", " — Doubao"];
const HOST_NAME: &str = "豆包";

#[cfg(windows)]
const WINDOW_TITLE_UNITS: usize = 512;

pub(super) const HARNESS: Harness = Harness {
    id: PROVIDER,
    hooks: None,
    status_light: None,
    sessions: Some(|roots: &ScanRoots, now, window_ms| match roots.local_app_dir {
        Some(_) => sessions(now, window_ms),
        None => Vec::new(),
    }),
    remote: None,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DoubaoWindow {
    pub(super) pid: u32,
    pub(super) title: String,
    pub(super) visible: bool,
    pub(super) minimized: bool,
    pub(super) exe_path: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct DoubaoSnapshot {
    pub(super) windows: Vec<DoubaoWindow>,
    pub(super) process_running: bool,
    pub(super) running_exe: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TrackedSession {
    session_id: String,
    title: String,
    last_seen_at: i64,
    exe_path: Option<String>,
}

#[derive(Default)]
pub(super) struct Tracker {
    last: Option<TrackedSession>,
}

static TRACKER: Mutex<Tracker> = Mutex::new(Tracker { last: None });

pub(super) fn prompt_files(_home_dir: &Path) -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(any(windows, test))]
fn file_name_of(path: &str) -> Option<&str> {
    path.rsplit(['/', '\\'])
        .next()
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

#[cfg(any(windows, test))]
pub(super) fn is_doubao_process(image_path: Option<&str>, fallback_exe: Option<&str>) -> bool {
    let exe_name = image_path
        .and_then(file_name_of)
        .or_else(|| fallback_exe.map(str::trim).filter(|name| !name.is_empty()));
    let Some(exe_name) = exe_name else {
        return false;
    };
    if crate::system::browsers::is_browser(image_path.unwrap_or(""), exe_name) {
        return false;
    }
    EXES.iter().any(|wanted| wanted.eq_ignore_ascii_case(exe_name))
}

pub(super) fn parse_session_title(raw_title: &str) -> Option<String> {
    let trimmed = raw_title.trim();
    if trimmed.is_empty() {
        return None;
    }
    for suffix in TITLE_SUFFIXES {
        if let Some(prefix) = trimmed.strip_suffix(suffix) {
            let candidate = prefix.trim();
            if !candidate.is_empty()
                && !candidate.eq_ignore_ascii_case("doubao")
                && candidate != HOST_NAME
            {
                return display_title(candidate);
            }
        }
    }
    None
}

pub(super) fn session_id_for(title: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in title.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("doubao-{hash:016x}")
}

fn build_summary(tracked: &TrackedSession, closed: bool) -> AgentSessionSummary {
    AgentSessionSummary {
        provider: PROVIDER,
        session_id: tracked.session_id.clone(),
        cwd: None,
        title: Some(tracked.title.clone()),
        title_source: Some(TITLE_FROM_AGENT),
        model: None,
        effort: None,
        phase: "completed",
        last_message: None,
        reply_marker: None,
        reply_asks: false,
        updated_at: tracked.last_seen_at,
        host: Some(SessionHost {
            name: HOST_NAME.to_string(),
            exe: tracked.exe_path.clone(),
            kind: "app",
        }),
        turn_started_at: None,
        last_prompt: None,
        current_tool: None,
        permission_mode: None,
        subagents: 0,
        background_tasks: 0,
        compacting: false,
        todos: None,
        closed,
        remote_host: None,
        context_tokens: None,
        context_percent: None,
        parent_id: None,
    }
}

fn best_titled_window(windows: &[DoubaoWindow]) -> Option<(&DoubaoWindow, String)> {
    windows
        .iter()
        .filter_map(|window| Some((window, parse_session_title(&window.title)?)))
        .max_by_key(|(window, _)| (u8::from(window.visible && !window.minimized), u8::from(window.visible)))
}

impl Tracker {
    pub(super) fn reconcile(&mut self, snapshot: &DoubaoSnapshot, now: i64, window_ms: i64) -> Option<AgentSessionSummary> {
        if let Some((window, title)) = best_titled_window(&snapshot.windows) {
            let session_id = session_id_for(&title);
            let exe_path = window.exe_path.clone().or_else(|| snapshot.running_exe.clone());
            let tracked = TrackedSession { session_id, title, last_seen_at: now, exe_path };
            self.last = Some(tracked.clone());
            return Some(build_summary(&tracked, false));
        }
        if snapshot.process_running {
            if let Some(tracked) = self.last.as_mut() {
                tracked.last_seen_at = now;
                if tracked.exe_path.is_none() {
                    tracked.exe_path = snapshot.running_exe.clone();
                }
                return Some(build_summary(tracked, false));
            }
            return None;
        }
        if let Some(tracked) = self.last.as_ref() {
            if now - tracked.last_seen_at <= window_ms {
                return Some(build_summary(tracked, true));
            }
        }
        self.last = None;
        None
    }
}

#[cfg(any(windows, test))]
pub(super) fn pick_focus_window(windows: &[DoubaoWindow], wanted_title: Option<&str>) -> Option<usize> {
    let wanted = wanted_title.map(str::trim).filter(|text| !text.is_empty());
    windows
        .iter()
        .enumerate()
        .max_by_key(|(_, window)| {
            let parsed = parse_session_title(&window.title);
            let matches_title = wanted.is_some_and(|want| parsed.as_deref() == Some(want) || window.title.contains(want));
            (
                u8::from(matches_title),
                u8::from(window.visible && !window.minimized),
                u8::from(window.visible),
                u8::from(parsed.is_some()),
                u8::from(!window.title.trim().is_empty()),
            )
        })
        .map(|(index, _)| index)
}

#[cfg(windows)]
fn read_snapshot() -> DoubaoSnapshot {
    use crate::win32;

    let pid_names = win32::process::process_names_by_pid();
    let mut process_running = false;
    let mut running_exe = None;
    for (&pid, name) in &pid_names {
        let path = win32::process::image_path(pid);
        if is_doubao_process(path.as_deref(), Some(name.as_str())) {
            process_running = true;
            if running_exe.is_none() {
                running_exe = path;
            }
        }
    }
    let mut windows = Vec::new();
    let _ = win32::window::for_each_top_level_window(|hwnd| {
        if win32::window::has_owner(hwnd) || win32::window::is_tool_or_no_activate(hwnd) {
            return;
        }
        let pid = win32::process::window_process_id(hwnd);
        let path = win32::process::image_path(pid);
        let fallback = pid_names.get(&pid).map(String::as_str);
        if !is_doubao_process(path.as_deref(), fallback) {
            return;
        }
        process_running = true;
        let title = win32::window::window_text(hwnd, WINDOW_TITLE_UNITS);
        let visible = win32::window::is_visible(hwnd);
        let minimized = win32::window::is_minimized(hwnd);
        windows.push(DoubaoWindow { pid, title, visible, minimized, exe_path: path });
    });
    DoubaoSnapshot { windows, process_running, running_exe }
}

#[cfg(not(windows))]
fn read_snapshot() -> DoubaoSnapshot {
    DoubaoSnapshot::default()
}

fn sessions(now: i64, window_ms: i64) -> Vec<AgentSessionSummary> {
    let snapshot = read_snapshot();
    let mut tracker = TRACKER.lock().unwrap_or_else(PoisonError::into_inner);
    tracker.reconcile(&snapshot, now, window_ms).into_iter().collect()
}

#[cfg(windows)]
pub(super) fn app_running() -> bool {
    let pid_names = crate::win32::process::process_names_by_pid();
    pid_names.iter().any(|(&pid, name)| {
        let path = crate::win32::process::image_path(pid);
        is_doubao_process(path.as_deref(), Some(name.as_str()))
    })
}

#[cfg(not(windows))]
pub(super) fn app_running() -> bool {
    false
}

#[cfg(windows)]
fn find_and_focus_window(wanted_title: Option<&str>) -> Option<FocusedWindow> {
    use crate::win32;

    let pid_names = win32::process::process_names_by_pid();
    let mut handles = Vec::new();
    let mut candidates = Vec::new();
    let _ = win32::window::for_each_top_level_window(|hwnd| {
        if win32::window::has_owner(hwnd) || win32::window::is_tool_or_no_activate(hwnd) {
            return;
        }
        let pid = win32::process::window_process_id(hwnd);
        let path = win32::process::image_path(pid);
        let fallback = pid_names.get(&pid).map(String::as_str);
        if !is_doubao_process(path.as_deref(), fallback) {
            return;
        }
        let title = win32::window::window_text(hwnd, WINDOW_TITLE_UNITS);
        let visible = win32::window::is_visible(hwnd);
        let minimized = win32::window::is_minimized(hwnd);
        handles.push((hwnd, pid));
        candidates.push(DoubaoWindow { pid, title, visible, minimized, exe_path: path });
    });
    let index = pick_focus_window(&candidates, wanted_title)?;
    let (hwnd, pid) = handles[index];
    Some(super::window_focus::focus_window(hwnd, pid, APP.to_string(), false))
}

#[cfg(windows)]
fn wake_main_window() -> bool {
    let Some(exe) = crate::platform::process::running_executable(&EXES) else {
        return false;
    };
    crate::win32::window::allow_set_foreground_window(u32::MAX);
    std::process::Command::new(exe).spawn().is_ok()
}

#[cfg(windows)]
pub(super) fn focus_session_window(wanted_title: Option<&str>) -> Option<FocusedWindow> {
    find_and_focus_window(wanted_title).or_else(|| {
        super::workbuddy_focus::wake_and_find(
            wake_main_window,
            || find_and_focus_window(wanted_title),
            super::workbuddy_focus::wait_for_window,
        )
    })
}

#[cfg(not(windows))]
pub(super) fn focus_session_window(_wanted_title: Option<&str>) -> Option<FocusedWindow> {
    None
}

#[cfg(test)]
#[path = "doubao_tests.rs"]
mod tests;
