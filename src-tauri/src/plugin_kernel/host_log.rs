use std::{
    collections::VecDeque,
    path::Path,
    sync::{Mutex, OnceLock, PoisonError},
};

use plugin_base::{Event, HostState};

use crate::home_dir::panic_log::{append_capped, now_text, sanitize_single_line};

pub(crate) const FILE_NAME: &str = "plugin-host-errors.log";
const ASKED_TO_RESTART: &str = "asked to restart";
const MAX_STDERR_LINES: usize = 20;
const MAX_REASON_CHARS: usize = 240;
const MAX_STDERR_LINE_CHARS: usize = 240;

#[derive(Default)]
struct StderrRing {
    lines: VecDeque<String>,
}

impl StderrRing {
    fn push(&mut self, line: &str) {
        let cleaned = sanitize_single_line(line, MAX_STDERR_LINE_CHARS);
        if cleaned == "-" {
            return;
        }
        if self.lines.len() >= MAX_STDERR_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(cleaned);
    }

    fn take(&mut self) -> Vec<String> {
        self.lines.drain(..).collect()
    }

    fn clear(&mut self) {
        self.lines.clear();
    }
}

fn ring() -> &'static Mutex<StderrRing> {
    static RING: OnceLock<Mutex<StderrRing>> = OnceLock::new();
    RING.get_or_init(|| Mutex::new(StderrRing::default()))
}

pub(crate) fn observe(home: &Path, event: &Event) {
    match event {
        Event::Stderr(line) => {
            ring().lock().unwrap_or_else(PoisonError::into_inner).push(line);
        }
        Event::State(HostState::Starting { .. }) => {
            ring().lock().unwrap_or_else(PoisonError::into_inner).clear();
        }
        Event::State(HostState::Down { generation, reason, .. }) => {
            let tail = ring().lock().unwrap_or_else(PoisonError::into_inner).take();
            if reason == ASKED_TO_RESTART {
                return;
            }
            let entry = format_down_entry(&now_text(), env!("CARGO_PKG_VERSION"), *generation, reason, &tail);
            append_capped(&home.join(FILE_NAME), &entry);
        }
        Event::State(HostState::Ready { .. } | HostState::Stopped) | Event::Notification { .. } => {}
    }
}

fn format_down_entry(time: &str, version: &str, generation: u32, reason: &str, stderr_tail: &[String]) -> String {
    let reason = sanitize_single_line(reason, MAX_REASON_CHARS);
    let mut out = format!("{time} v{version} gen={generation} reason={reason} stderr={}\n", stderr_tail.len());
    for line in stderr_tail {
        out.push_str("  ");
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn ring_keeps_last_20_sanitized_non_empty_stderr_lines() {
        let mut buf = StderrRing::default();
        buf.push("   \n\t ");
        for idx in 1..=25 {
            buf.push(&format!("line-{idx} token=secret-{idx} alice@example.com"));
        }
        let lines = buf.take();
        assert_eq!(lines.len(), MAX_STDERR_LINES);
        assert_eq!(lines[0], "line-6 token=[REDACTED] [REDACTED_EMAIL]");
        assert_eq!(lines[19], "line-25 token=[REDACTED] [REDACTED_EMAIL]");
        assert!(buf.take().is_empty());
    }

    #[test]
    fn formats_and_writes_capped_host_down_entry() {
        let dir = std::env::temp_dir().join(format!("fuyu-plugin-host-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let mut buf = StderrRing::default();
        buf.push("Error: EACCES at /Users/alice/.fuyu/plugins-v3/index.mjs");
        buf.push("Authorization: Bearer sk-1234567890abcdef");
        let tail = buf.take();
        let entry = format_down_entry(
            "2026-12-07 10:00:00+08:00",
            "0.3.16-beta.10",
            2,
            "the plugin host exited (exit code: 1) api_key=abc123",
            &tail,
        );
        assert_eq!(
            entry,
            "2026-12-07 10:00:00+08:00 v0.3.16-beta.10 gen=2 reason=the plugin host exited (exit code: 1) api_key=[REDACTED] stderr=2\n  Error: EACCES at /Users/alice/.fuyu/plugins-v3/index.mjs\n  Authorization: Bearer [REDACTED]\n"
        );
        let path = dir.join(FILE_NAME);
        append_capped(&path, &entry);
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text, entry);
        fs::remove_dir_all(&dir).unwrap();
    }
}
