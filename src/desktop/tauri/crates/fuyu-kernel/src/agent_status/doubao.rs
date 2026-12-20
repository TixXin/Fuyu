#[cfg(any(windows, test))]
use std::collections::HashMap;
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

pub const PROVIDER: &str = "doubao";
pub const APP: &str = "doubao";
#[cfg(any(windows, test))]
const EXES: [&str; 2] = ["Doubao.exe", "doubao"];
const TITLE_SUFFIXES: [&str; 4] = [" - 豆包", " — 豆包", " - Doubao", " — Doubao"];
const HOST_NAME: &str = "豆包";
const SNAPSHOT_CACHE_TTL_MS: i64 = 1_000;
const ABSENT_CACHE_TTL_MS: i64 = 3_000;

#[cfg(windows)]
const WINDOW_TITLE_UNITS: usize = 512;

pub const HARNESS: Harness = Harness {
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
pub struct DoubaoWindow {
    pub pid: u32,
    pub title: String,
    pub visible: bool,
    pub minimized: bool,
    pub exe_path: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DoubaoSnapshot {
    pub windows: Vec<DoubaoWindow>,
    pub process_running: bool,
    pub running_exe: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TrackedSession {
    session_id: String,
    title: String,
    last_seen_at: i64,
    exe_path: Option<String>,
}

#[derive(Default)]
pub struct Tracker {
    last: Option<TrackedSession>,
}

static TRACKER: Mutex<Tracker> = Mutex::new(Tracker { last: None });
static SNAPSHOT_CACHE: Mutex<SnapshotCache> = Mutex::new(SnapshotCache::new());

#[derive(Default)]
struct SnapshotCache {
    cached: Option<(i64, DoubaoSnapshot)>,
}

impl SnapshotCache {
    const fn new() -> Self {
        Self { cached: None }
    }

    fn get_or_read(&mut self, now: i64, read: impl FnOnce() -> DoubaoSnapshot) -> DoubaoSnapshot {
        if let Some((captured_at, snapshot)) = &self.cached {
            let ttl = if snapshot.process_running { SNAPSHOT_CACHE_TTL_MS } else { ABSENT_CACHE_TTL_MS };
            if now >= *captured_at && now - *captured_at < ttl {
                return snapshot.clone();
            }
        }
        let fresh = read();
        self.cached = Some((now, fresh.clone()));
        fresh
    }
}

pub fn prompt_files(_home_dir: &Path) -> Vec<PathBuf> {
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
pub fn is_doubao_process(image_path: Option<&str>, fallback_exe: Option<&str>) -> bool {
    let exe_name = image_path
        .and_then(file_name_of)
        .or_else(|| fallback_exe.map(str::trim).filter(|name| !name.is_empty()));
    let Some(exe_name) = exe_name else {
        return false;
    };
    if crate::agent_status::env::is_browser(image_path.unwrap_or(""), exe_name) {
        return false;
    }
    EXES.iter().any(|wanted| wanted.eq_ignore_ascii_case(exe_name))
}

pub fn parse_session_title(raw_title: &str) -> Option<String> {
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

pub fn session_id_for(title: &str) -> String {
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
        failure_reason: None,
    }
}

fn best_titled_window(windows: &[DoubaoWindow]) -> Option<(&DoubaoWindow, String)> {
    windows
        .iter()
        .filter_map(|window| Some((window, parse_session_title(&window.title)?)))
        .max_by_key(|(window, _)| (u8::from(window.visible && !window.minimized), u8::from(window.visible)))
}

impl Tracker {
    pub fn reconcile(&mut self, snapshot: &DoubaoSnapshot, now: i64, window_ms: i64) -> Option<AgentSessionSummary> {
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
pub fn pick_focus_window(windows: &[DoubaoWindow], wanted_title: Option<&str>) -> Option<usize> {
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

#[cfg(any(windows, test))]
fn matches_doubao_exe_name(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty() && EXES.iter().any(|wanted| wanted.eq_ignore_ascii_case(trimmed))
}

#[cfg(any(windows, test))]
fn collect_snapshot<FPath, FWindows>(
    pid_names: &HashMap<u32, String>,
    mut image_path: FPath,
    enumerate_windows: FWindows,
) -> DoubaoSnapshot
where
    FPath: FnMut(u32) -> Option<String>,
    FWindows: FnOnce(&HashMap<u32, Option<String>>) -> Vec<DoubaoWindow>,
{
    let mut running_exe = None;
    let mut doubao_pids = HashMap::new();
    for (&pid, name) in pid_names {
        if !matches_doubao_exe_name(name) {
            continue;
        }
        let path = image_path(pid);
        if is_doubao_process(path.as_deref(), Some(name.as_str())) {
            if running_exe.is_none() {
                running_exe = path.clone();
            }
            doubao_pids.insert(pid, path);
        }
    }
    if doubao_pids.is_empty() {
        return DoubaoSnapshot::default();
    }
    let windows = enumerate_windows(&doubao_pids);
    DoubaoSnapshot { windows, process_running: true, running_exe }
}

#[cfg(windows)]
fn read_snapshot() -> DoubaoSnapshot {
    use fuyu_platform::win32;

    let pid_names = win32::process::process_names_by_pid();
    collect_snapshot(&pid_names, win32::process::image_path, |doubao_pids| {
        let mut windows = Vec::new();
        let _ = win32::window::for_each_top_level_window(|hwnd| {
            if win32::window::has_owner(hwnd) || win32::window::is_tool_or_no_activate(hwnd) {
                return;
            }
            let pid = win32::process::window_process_id(hwnd);
            let Some(path) = doubao_pids.get(&pid) else {
                return;
            };
            let title = win32::window::window_text(hwnd, WINDOW_TITLE_UNITS);
            let visible = win32::window::is_visible(hwnd);
            let minimized = win32::window::is_minimized(hwnd);
            windows.push(DoubaoWindow { pid, title, visible, minimized, exe_path: path.clone() });
        });
        windows
    })
}

#[cfg(not(windows))]
fn read_snapshot() -> DoubaoSnapshot {
    DoubaoSnapshot::default()
}

fn sessions(now: i64, window_ms: i64) -> Vec<AgentSessionSummary> {
    let snapshot = SNAPSHOT_CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_read(now, read_snapshot);
    let mut tracker = TRACKER.lock().unwrap_or_else(PoisonError::into_inner);
    tracker.reconcile(&snapshot, now, window_ms).into_iter().collect()
}

#[cfg(windows)]
pub fn app_running() -> bool {
    let pid_names = fuyu_platform::win32::process::process_names_by_pid();
    pid_names.iter().any(|(&pid, name)| {
        if !matches_doubao_exe_name(name) {
            return false;
        }
        let path = fuyu_platform::win32::process::image_path(pid);
        is_doubao_process(path.as_deref(), Some(name.as_str()))
    })
}

#[cfg(not(windows))]
pub fn app_running() -> bool {
    false
}

#[cfg(windows)]
fn find_and_focus_window(wanted_title: Option<&str>) -> Option<FocusedWindow> {
    use fuyu_platform::win32;

    let pid_names = win32::process::process_names_by_pid();
    let mut doubao_pids = HashMap::new();
    for (&pid, name) in &pid_names {
        if !matches_doubao_exe_name(name) {
            continue;
        }
        let path = win32::process::image_path(pid);
        if is_doubao_process(path.as_deref(), Some(name.as_str())) {
            doubao_pids.insert(pid, path);
        }
    }
    if doubao_pids.is_empty() {
        return None;
    }
    let mut handles = Vec::new();
    let mut candidates = Vec::new();
    let _ = win32::window::for_each_top_level_window(|hwnd| {
        if win32::window::has_owner(hwnd) || win32::window::is_tool_or_no_activate(hwnd) {
            return;
        }
        let pid = win32::process::window_process_id(hwnd);
        let Some(path) = doubao_pids.get(&pid) else {
            return;
        };
        let title = win32::window::window_text(hwnd, WINDOW_TITLE_UNITS);
        let visible = win32::window::is_visible(hwnd);
        let minimized = win32::window::is_minimized(hwnd);
        handles.push((hwnd, pid));
        candidates.push(DoubaoWindow { pid, title, visible, minimized, exe_path: path.clone() });
    });
    let index = pick_focus_window(&candidates, wanted_title)?;
    let (hwnd, pid) = handles[index];
    Some(super::window_focus::focus_window(hwnd, pid, APP.to_string(), false))
}

#[cfg(windows)]
fn wake_main_window() -> bool {
    let Some(exe) = fuyu_platform::platform::process::running_executable(&EXES) else {
        return false;
    };
    fuyu_platform::win32::window::allow_set_foreground_window(u32::MAX);
    std::process::Command::new(exe).spawn().is_ok()
}

#[cfg(windows)]
pub fn focus_session_window(wanted_title: Option<&str>) -> Option<FocusedWindow> {
    find_and_focus_window(wanted_title).or_else(|| {
        super::workbuddy_focus::wake_and_find(
            wake_main_window,
            || find_and_focus_window(wanted_title),
            super::workbuddy_focus::wait_for_window,
        )
    })
}

#[cfg(not(windows))]
pub fn focus_session_window(_wanted_title: Option<&str>) -> Option<FocusedWindow> {
    None
}

#[cfg(test)]
#[path = "doubao_tests.rs"]
mod tests;
