use std::{
    collections::VecDeque,
    path::Path,
    sync::{Mutex, OnceLock, PoisonError},
    time::Instant,
};

use plugin_base::{Event, HostState};
use serde_json::Value;

use crate::home_dir::panic_log::{append_capped, now_text, sanitize_single_line};

pub(crate) const FILE_NAME: &str = fuyu_kernel::home_dir::PLUGIN_HOST_LOG;
const ASKED_TO_RESTART: &str = "asked to restart";
const MAX_STDERR_LINES: usize = 20;
const MAX_ERROR_LINES: usize = 10;
const MAX_LINES_PER_ERROR: usize = 4;
const MAX_REASON_CHARS: usize = 240;
const MAX_STDERR_LINE_CHARS: usize = 240;

#[derive(Default)]
struct HostLogState {
    stderr: VecDeque<String>,
    errors: VecDeque<String>,
    started_at: Option<Instant>,
    ready: bool,
}

struct DownSnapshot {
    stderr: Vec<String>,
    errors: Vec<String>,
    stage: &'static str,
    uptime_ms: u128,
}

fn push_capped(queue: &mut VecDeque<String>, limit: usize, line: &str) {
    let cleaned = sanitize_single_line(line, MAX_STDERR_LINE_CHARS);
    if cleaned == "-" {
        return;
    }
    if queue.len() >= limit {
        queue.pop_front();
    }
    queue.push_back(cleaned);
}

fn push_multiline(queue: &mut VecDeque<String>, limit: usize, prefix: &str, text: &str) {
    let mut kept = 0usize;
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let line = format!("{prefix} {trimmed}");
        push_capped(queue, limit, &line);
        kept += 1;
        if kept >= MAX_LINES_PER_ERROR {
            break;
        }
    }
}

impl HostLogState {
    fn push_stderr(&mut self, line: &str) {
        push_capped(&mut self.stderr, MAX_STDERR_LINES, line);
    }

    fn record_notification(&mut self, method: &str, params: &Value) {
        match method {
            "fatal" => {
                if let Some(message) = params.get("message").and_then(Value::as_str) {
                    push_multiline(&mut self.errors, MAX_ERROR_LINES, "[fatal]", message);
                }
            }
            "log" => {
                if params.get("type").and_then(Value::as_str) != Some("error") {
                    return;
                }
                let Some(text) = params.get("text").and_then(Value::as_str) else {
                    return;
                };
                let name = params
                    .get("name")
                    .and_then(Value::as_str)
                    .map(|value| sanitize_single_line(value, 48))
                    .filter(|value| value != "-")
                    .unwrap_or_else(|| "host".to_string());
                let prefix = format!("[error {name}]");
                push_multiline(&mut self.errors, MAX_ERROR_LINES, &prefix, text);
            }
            _ => {}
        }
    }

    fn reset(&mut self, now: Instant) {
        self.stderr.clear();
        self.errors.clear();
        self.started_at = Some(now);
        self.ready = false;
    }

    fn mark_ready(&mut self) {
        self.ready = true;
    }

    fn take_down(&mut self, now: Instant) -> DownSnapshot {
        let stage = if self.ready { "ready" } else { "starting" };
        let uptime_ms = self.started_at.map(|started| now.saturating_duration_since(started).as_millis()).unwrap_or(0);
        self.started_at = None;
        self.ready = false;
        DownSnapshot {
            stderr: self.stderr.drain(..).collect(),
            errors: self.errors.drain(..).collect(),
            stage,
            uptime_ms,
        }
    }
}

fn state() -> &'static Mutex<HostLogState> {
    static STATE: OnceLock<Mutex<HostLogState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(HostLogState::default()))
}

pub(crate) fn observe(home: &Path, event: &Event) {
    observe_with(&mut state().lock().unwrap_or_else(PoisonError::into_inner), home, event, Instant::now());
}

fn observe_with(log: &mut HostLogState, home: &Path, event: &Event, now: Instant) {
    match event {
        Event::Stderr(line) => log.push_stderr(line),
        Event::Notification { method, params } => log.record_notification(method, params),
        Event::State(HostState::Starting { .. }) => log.reset(now),
        Event::State(HostState::Ready { .. }) => log.mark_ready(),
        Event::State(HostState::Down { generation, reason, .. }) => {
            let snapshot = log.take_down(now);
            if reason == ASKED_TO_RESTART {
                return;
            }
            let entry = format_down_entry(&now_text(), env!("CARGO_PKG_VERSION"), *generation, reason, &snapshot);
            append_capped(&home.join(FILE_NAME), &entry);
        }
        Event::State(HostState::Stopped) => {}
    }
}

fn format_down_entry(time: &str, version: &str, generation: u32, reason: &str, snapshot: &DownSnapshot) -> String {
    let reason = sanitize_single_line(reason, MAX_REASON_CHARS);
    let mut out = format!(
        "{time} v{version} gen={generation} stage={} uptime={}ms reason={reason} stderr={} errors={}\n",
        snapshot.stage,
        snapshot.uptime_ms,
        snapshot.stderr.len(),
        snapshot.errors.len(),
    );
    for line in &snapshot.stderr {
        out.push_str("  ");
        out.push_str(line);
        out.push('\n');
    }
    for line in &snapshot.errors {
        out.push_str("  ");
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
#[path = "host_log_tests.rs"]
mod tests;
