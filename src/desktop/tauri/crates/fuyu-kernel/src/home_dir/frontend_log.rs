use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

use super::panic_log::{append_capped, now_text, sanitize_single_line};

pub const FILE_NAME: &str = "frontend-errors.log";
pub const ISLAND_FRAMES_KIND: &str = "island-frames";
pub const ISLAND_FRAMES_FILE_NAME: &str = "island-frames.log";
const MAX_LABEL_CHARS: usize = 64;
const MAX_KIND_CHARS: usize = 24;
const MAX_MESSAGE_CHARS: usize = 300;
const MAX_STACK_CHARS: usize = 900;
const MAX_LINE_BYTES: usize = 1200;
const MAX_RAW_MESSAGE_BYTES: usize = 8 * 1024;
const MAX_RAW_STACK_BYTES: usize = 32 * 1024;
const REPORT_WINDOW: Duration = Duration::from_secs(60);
const WINDOW_REPORTS: u32 = 60;
const PLUGIN_WINDOW_REPORTS: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source<'a> {
    PluginWindows,
    Window(&'a str),
}

#[derive(Default)]
pub struct ReportLimiter {
    seen: Mutex<BTreeMap<String, (Instant, u32)>>,
}

impl ReportLimiter {
    pub const fn new() -> Self {
        Self { seen: Mutex::new(BTreeMap::new()) }
    }

    pub fn allow(&self, source: Source<'_>, now: Instant) -> bool {
        let (key, limit) = match source {
            Source::PluginWindows => (String::new(), PLUGIN_WINDOW_REPORTS),
            Source::Window(label) => (label.to_owned(), WINDOW_REPORTS),
        };
        let Ok(mut seen) = self.seen.lock() else {
            return false;
        };
        seen.retain(|_, (since, _)| now.saturating_duration_since(*since) < REPORT_WINDOW);
        let (_, count) = seen.entry(key).or_insert((now, 0));
        *count += 1;
        *count <= limit
    }
}

pub fn record(home: &Path, version: &str, label: &str, kind: &str, message: &str, stack: Option<&str>) {
    let message = truncate_utf8_bytes(message, MAX_RAW_MESSAGE_BYTES);
    let stack = stack.map(|stack| truncate_utf8_bytes(stack, MAX_RAW_STACK_BYTES));
    let file_name = target_file(kind);
    let line = format_line(&now_text(), version, label, kind, &message, stack.as_deref());
    append_capped(&home.join(file_name), &line);
}

pub fn target_file(kind: &str) -> &'static str {
    if kind_label(kind) == ISLAND_FRAMES_KIND {
        ISLAND_FRAMES_FILE_NAME
    } else {
        FILE_NAME
    }
}

pub fn is_non_error_line(line: &str) -> bool {
    let head = line.split(" msg=").next().unwrap_or(line);
    head.ends_with(" kind=island-frames")
}

pub fn has_real_errors(path: &Path) -> bool {
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    text.lines().any(|line| !line.trim().is_empty() && !is_non_error_line(line))
}

fn kind_label(raw: &str) -> String {
    let kept: String = raw.chars().filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-').take(MAX_KIND_CHARS).collect();
    if kept.is_empty() {
        "other".to_string()
    } else {
        kept
    }
}

fn truncate_utf8_bytes(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    if max_bytes <= 3 {
        return ".".repeat(max_bytes);
    }
    let limit = max_bytes - 3;
    let mut end = 0;
    for (idx, ch) in text.char_indices() {
        if idx + ch.len_utf8() > limit {
            break;
        }
        end = idx + ch.len_utf8();
    }
    format!("{}...", &text[..end])
}

fn format_line(time: &str, version: &str, label: &str, kind: &str, message: &str, stack: Option<&str>) -> String {
    let window = sanitize_single_line(label, MAX_LABEL_CHARS).replace(' ', "_");
    let message = sanitize_single_line(message, MAX_MESSAGE_CHARS);
    let prefix = format!("{time} v{version} window={window} kind={} msg={message} stack=", kind_label(kind));
    let stack = sanitize_single_line(stack.unwrap_or_default(), MAX_STACK_CHARS);
    let full = format!("{prefix}{stack}\n");
    if full.len() <= MAX_LINE_BYTES {
        return full;
    }
    let available = MAX_LINE_BYTES.saturating_sub(prefix.len() + 1);
    if available == 0 {
        return format!("{}\n", truncate_utf8_bytes(prefix.trim_end(), MAX_LINE_BYTES.saturating_sub(1)));
    }
    let fitted_stack = truncate_utf8_bytes(&stack, available);
    format!("{prefix}{fitted_stack}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_has_time_version_window_kind_redacted_message_and_stack() {
        let line = format_line(
            "2026-11-19 12:10:00+08:00",
            "0.3.11",
            "main",
            "render",
            "TypeError: Bearer secret-tok\n(reading 'title') for alice@example.com",
            Some("at IslandShell (assets/IslandApp-abc.js:1:2345)\n    at IslandApp (assets/IslandApp-abc.js:1:9)"),
        );
        assert_eq!(
            line,
            "2026-11-19 12:10:00+08:00 v0.3.11 window=main kind=render msg=TypeError: Bearer [REDACTED] (reading 'title') for [REDACTED_EMAIL] stack=at IslandShell (assets/IslandApp-abc.js:1:2345) at IslandApp (assets/IslandApp-abc.js:1:9)\n"
        );
    }

    #[test]
    fn caps_full_line_at_1200_bytes_safely_for_ascii_and_multibyte_utf8() {
        let line = format_line("t", "1.0.0", "pin 3\n", "re nder\n=x", &"字".repeat(400), None);
        assert!(line.len() <= MAX_LINE_BYTES);
        assert_eq!(line.matches('\n').count(), 1);
        assert!(line.starts_with("t v1.0.0 window=pin_3 kind=renderx msg="));

        assert_eq!(format_line("t", "1.0.0", "main", "\n", "", Some(" \n")), "t v1.0.0 window=main kind=other msg=- stack=-\n");

        let long_stack = "s".repeat(1500);
        let fitted = format_line("2026-12-07 10:00:00+08:00", "0.3.16-beta.10", "main", "error", "boom", Some(&long_stack));
        assert!(fitted.len() <= MAX_LINE_BYTES);
        assert!(fitted.len() > 900);
        assert!(fitted.ends_with("...\n"));
        assert_eq!(fitted.matches('\n').count(), 1);
    }

    #[test]
    fn a_window_that_keeps_reporting_is_held_back_for_the_rest_of_the_minute() {
        let limiter = ReportLimiter::new();
        let start = Instant::now();
        let accepted = |source, now, tries: u32| (0..tries).filter(|_| limiter.allow(source, now)).count() as u32;
        assert_eq!(accepted(Source::PluginWindows, start, 500), PLUGIN_WINDOW_REPORTS);
        assert_eq!(accepted(Source::Window("main"), start, 500), WINDOW_REPORTS);
        assert_eq!(accepted(Source::Window("settings"), start, 5), 5);
        assert_eq!(accepted(Source::PluginWindows, start + REPORT_WINDOW / 2, 5), 0);
        assert_eq!(accepted(Source::PluginWindows, start + REPORT_WINDOW, 500), PLUGIN_WINDOW_REPORTS);
    }

    #[test]
    fn an_oversized_report_is_cut_before_it_is_written() {
        let home = std::env::temp_dir().join(format!("fuyu-frontend-log-{}", std::process::id()));
        fs::create_dir_all(&home).expect("home");
        let huge = "字 ".repeat(2 * 1024 * 1024);
        record(&home, "1.0.0", "plugin-window-1", "error", &huge, Some(&huge));
        let written = fs::read_to_string(home.join(FILE_NAME)).expect("log");
        assert_eq!(written.lines().count(), 1);
        assert!(written.len() <= MAX_LINE_BYTES);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn routes_island_frames_to_separate_log_and_flags_legacy_lines() {
        assert_eq!(target_file("island-frames"), ISLAND_FRAMES_FILE_NAME);
        assert_eq!(target_file("render"), FILE_NAME);
        assert_eq!(target_file("error"), FILE_NAME);
        assert!(is_non_error_line(
            "2026-12-09 04:45:21-08:00 v0.3.17-beta.2 window=main kind=island-frames msg=close stack=-"
        ));
        assert!(!is_non_error_line(
            "2026-12-09 04:45:21-08:00 v0.3.17-beta.2 window=main kind=error msg=kind=island-frames stack=-"
        ));
    }
}
