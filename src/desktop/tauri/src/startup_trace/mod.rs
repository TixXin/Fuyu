use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Condvar, Mutex, OnceLock, PoisonError,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::{fs_write::replace_file, home_dir::fuyu_home};

pub(crate) const TRACE_FILE_NAME: &str = "startup-trace.json";
pub(crate) const ENABLED_MARKER_FILE: &str = "startup-trace.enabled";
pub(crate) const TRACE_ENV_VAR: &str = "FUYU_STARTUP_TRACE";
pub(crate) const DEFER_ENV_VAR: &str = "FUYU_STARTUP_DEFER";
pub(crate) const DEFER_SAFETY_CAP_MS: u64 = 1_500;
const SCHEMA_VERSION: u32 = 1;
const TOP_SLOWEST_LIMIT: usize = 5;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StartupSpan {
    pub name: String,
    pub category: String,
    pub start_ms: f64,
    pub duration_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StartupMilestone {
    pub name: String,
    pub at_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StartupTraceReport {
    pub schema_version: u32,
    pub pid: u32,
    pub platform: String,
    pub boot_epoch_ms: u64,
    pub recorded_at_ms: u64,
    pub deferred_mode: bool,
    pub spans: Vec<StartupSpan>,
    pub milestones: Vec<StartupMilestone>,
    pub top_slowest: Vec<StartupSpan>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontendStartupSpanInput {
    pub name: String,
    pub start_epoch_ms: f64,
    pub duration_ms: f64,
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontendStartupMilestoneInput {
    pub name: String,
    pub epoch_ms: f64,
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontendStartupTracePayload {
    pub window: String,
    pub spans: Vec<FrontendStartupSpanInput>,
    pub milestones: Vec<FrontendStartupMilestoneInput>,
}

pub(crate) struct StartupRecorder {
    boot: Instant,
    boot_epoch_ms: u64,
    deferred_mode: bool,
    output_path: Option<PathBuf>,
    spans: Vec<StartupSpan>,
    milestones: Vec<StartupMilestone>,
}

impl StartupRecorder {
    pub(crate) fn new(boot: Instant, boot_epoch_ms: u64, deferred_mode: bool) -> Self {
        Self {
            boot,
            boot_epoch_ms,
            deferred_mode,
            output_path: None,
            spans: Vec::new(),
            milestones: Vec::new(),
        }
    }

    pub(crate) fn set_output_path(&mut self, path: PathBuf) {
        self.output_path = Some(path);
    }

    pub(crate) fn elapsed_ms(&self) -> f64 {
        round_ms(self.boot.elapsed().as_secs_f64() * 1000.0)
    }

    pub(crate) fn record_span(
        &mut self,
        category: &str,
        name: &str,
        start_ms: f64,
        duration_ms: f64,
        detail: Option<String>,
    ) {
        self.spans.push(StartupSpan {
            name: name.to_owned(),
            category: category.to_owned(),
            start_ms: round_ms(start_ms.max(0.0)),
            duration_ms: round_ms(duration_ms.max(0.0)),
            detail,
        });
    }

    pub(crate) fn record_milestone(&mut self, name: &str, at_ms: f64, detail: Option<String>) {
        self.milestones.push(StartupMilestone {
            name: name.to_owned(),
            at_ms: round_ms(at_ms.max(0.0)),
            detail,
        });
    }

    pub(crate) fn record_frontend(&mut self, payload: FrontendStartupTracePayload) {
        let base = self.boot_epoch_ms as f64;
        let prefix = if payload.window.trim().is_empty() {
            "frontend".to_owned()
        } else {
            format!("frontend.{}", payload.window.trim())
        };
        for span in payload.spans {
            let start_ms = (span.start_epoch_ms - base).max(0.0);
            self.record_span(
                "frontend",
                &format!("{prefix}.{}", span.name),
                start_ms,
                span.duration_ms,
                span.detail,
            );
        }
        for milestone in payload.milestones {
            let at_ms = (milestone.epoch_ms - base).max(0.0);
            self.record_milestone(&format!("{prefix}.{}", milestone.name), at_ms, milestone.detail);
        }
    }

    pub(crate) fn report(&self) -> StartupTraceReport {
        let mut top = self.spans.clone();
        top.sort_by(|a, b| b.duration_ms.total_cmp(&a.duration_ms).then_with(|| a.name.cmp(&b.name)));
        top.truncate(TOP_SLOWEST_LIMIT);
        StartupTraceReport {
            schema_version: SCHEMA_VERSION,
            pid: std::process::id(),
            platform: std::env::consts::OS.to_owned(),
            boot_epoch_ms: self.boot_epoch_ms,
            recorded_at_ms: now_epoch_ms(),
            deferred_mode: self.deferred_mode,
            spans: self.spans.clone(),
            milestones: self.milestones.clone(),
            top_slowest: top,
        }
    }

    pub(crate) fn flush(&self) -> std::io::Result<bool> {
        let Some(path) = self.output_path.as_deref() else {
            return Ok(false);
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(&self.report())
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        replace_file(path, &bytes)?;
        Ok(true)
    }
}

pub(crate) struct DeferredGate {
    released: Mutex<bool>,
    notify: Condvar,
}

impl DeferredGate {
    pub(crate) fn new() -> Self {
        Self {
            released: Mutex::new(false),
            notify: Condvar::new(),
        }
    }

    pub(crate) fn release(&self) -> bool {
        let mut guard = self.released.lock().unwrap_or_else(PoisonError::into_inner);
        if *guard {
            return false;
        }
        *guard = true;
        self.notify.notify_all();
        true
    }

    pub(crate) fn wait_until_released(&self, cap: Duration) -> bool {
        let guard = self.released.lock().unwrap_or_else(PoisonError::into_inner);
        if *guard {
            return true;
        }
        let (guard, _) = self
            .notify
            .wait_timeout_while(guard, cap, |released| !*released)
            .unwrap_or_else(PoisonError::into_inner);
        *guard
    }
}

pub(crate) fn parse_bool_env(value: Option<&str>, default: bool) -> bool {
    let Some(raw) = value else {
        return default;
    };
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("1")
        || trimmed.eq_ignore_ascii_case("true")
        || trimmed.eq_ignore_ascii_case("yes")
    {
        return true;
    }
    if trimmed.eq_ignore_ascii_case("0")
        || trimmed.eq_ignore_ascii_case("false")
        || trimmed.eq_ignore_ascii_case("no")
    {
        return false;
    }
    default
}

pub(crate) fn should_defer_startup_from(env_value: Option<&str>) -> bool {
    parse_bool_env(env_value, true)
}

pub(crate) fn should_defer_startup() -> bool {
    let env = std::env::var(DEFER_ENV_VAR).ok();
    should_defer_startup_from(env.as_deref())
}

pub(crate) fn should_start_plugin_host_immediately(has_startup_link_arg: bool, defer_enabled: bool) -> bool {
    has_startup_link_arg || !defer_enabled
}

pub(crate) fn is_trace_enabled_for(env_value: Option<&str>, home: Option<&Path>) -> bool {
    if parse_bool_env(env_value, false) {
        return true;
    }
    home.is_some_and(|dir| dir.join(ENABLED_MARKER_FILE).exists())
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static RECORDER: OnceLock<Mutex<StartupRecorder>> = OnceLock::new();
static FIRST_FRAME_GATE: OnceLock<DeferredGate> = OnceLock::new();

fn gate() -> &'static DeferredGate {
    FIRST_FRAME_GATE.get_or_init(DeferredGate::new)
}

fn round_ms(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as u64)
}

pub(crate) fn boot(home: Option<&Path>) {
    let env = std::env::var(TRACE_ENV_VAR).ok();
    let enabled = is_trace_enabled_for(env.as_deref(), home);
    ENABLED.store(enabled, Ordering::Relaxed);
    if !enabled {
        return;
    }
    let boot = Instant::now();
    let boot_epoch_ms = now_epoch_ms();
    let mut recorder = StartupRecorder::new(boot, boot_epoch_ms, should_defer_startup());
    if let Some(dir) = home {
        recorder.set_output_path(dir.join(TRACE_FILE_NAME));
    }
    recorder.record_milestone("rust.run_start", 0.0, None);
    let _ = RECORDER.set(Mutex::new(recorder));
}

pub(crate) fn attach_home(app: &AppHandle) {
    if !is_enabled() {
        return;
    }
    let Ok(home) = fuyu_home(app.path()) else {
        return;
    };
    if let Some(slot) = RECORDER.get() {
        let mut guard = slot.lock().unwrap_or_else(PoisonError::into_inner);
        guard.set_output_path(home.join(TRACE_FILE_NAME));
    }
}

pub(crate) fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub(crate) fn measure<T>(category: &str, name: &str, f: impl FnOnce() -> T) -> T {
    if !is_enabled() {
        return f();
    }
    let start_ms = RECORDER
        .get()
        .map(|slot| slot.lock().unwrap_or_else(PoisonError::into_inner).elapsed_ms())
        .unwrap_or(0.0);
    let begin = Instant::now();
    let value = f();
    let duration_ms = begin.elapsed().as_secs_f64() * 1000.0;
    if let Some(slot) = RECORDER.get() {
        slot.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .record_span(category, name, start_ms, duration_ms, None);
    }
    value
}

pub(crate) fn mark(name: &str, detail: Option<String>) {
    if !is_enabled() {
        return;
    }
    if let Some(slot) = RECORDER.get() {
        let mut guard = slot.lock().unwrap_or_else(PoisonError::into_inner);
        let at_ms = guard.elapsed_ms();
        guard.record_milestone(name, at_ms, detail);
    }
}

pub(crate) fn mark_window(label: &str, stage: &str) {
    if !is_enabled() {
        return;
    }
    mark(&format!("window.{label}.{stage}"), None);
}

pub(crate) fn flush() {
    if !is_enabled() {
        return;
    }
    if let Some(slot) = RECORDER.get() {
        let guard = slot.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = guard.flush();
    }
}

pub(crate) fn wait_for_first_frame_or_timeout() -> bool {
    gate().wait_until_released(Duration::from_millis(DEFER_SAFETY_CAP_MS))
}

pub(crate) fn release_first_frame_gate() {
    if gate().release() {
        mark("island.first_frame_signal", None);
    }
}

pub(crate) fn shutdown() {
    gate().release();
    flush();
}

#[tauri::command]
pub fn get_startup_trace_enabled(app: AppHandle) -> bool {
    if is_enabled() {
        return true;
    }
    fuyu_home(app.path())
        .map(|home| home.join(ENABLED_MARKER_FILE).exists())
        .unwrap_or(false)
}

#[tauri::command]
pub async fn set_startup_trace_enabled(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let home = fuyu_home(app.path()).map_err(|error| error.to_string())?;
    let marker = home.join(ENABLED_MARKER_FILE);
    if enabled {
        fs::create_dir_all(&home).map_err(|error| error.to_string())?;
        replace_file(&marker, b"1\n").map_err(|error| error.to_string())?;
    } else if marker.exists() {
        fs::remove_file(&marker).map_err(|error| error.to_string())?;
    }
    Ok(enabled)
}

#[tauri::command]
pub fn notify_island_first_frame() {
    release_first_frame_gate();
}

#[tauri::command]
pub async fn record_frontend_startup_trace(payload: FrontendStartupTracePayload) {
    if !is_enabled() {
        return;
    }
    if let Some(slot) = RECORDER.get() {
        let mut guard = slot.lock().unwrap_or_else(PoisonError::into_inner);
        guard.record_frontend(payload);
        let _ = guard.flush();
    }
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::startup_trace::get_startup_trace_enabled,
            crate::startup_trace::set_startup_trace_enabled,
            crate::startup_trace::notify_island_first_frame,
            crate::startup_trace::record_frontend_startup_trace,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests;
