use std::{
    any::Any,
    backtrace::Backtrace,
    fs::{self, OpenOptions},
    io::Write,
    panic::{self, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::Once,
    time::SystemTime,
};

use super::log_redact::redact_sensitive;

pub(crate) const FILE_NAME: &str = "crash.log";
const EARLY_FILE_NAME: &str = "fuyu-early-crash.log";
const MAX_BYTES: u64 = 64 * 1024;
const MAX_SUMMARY_CHARS: usize = 240;
const MAX_THREAD_CHARS: usize = 64;
const MAX_BACKTRACE_FRAMES: usize = 12;
const MAX_BACKTRACE_CHARS: usize = 720;

static INSTALLED: Once = Once::new();

pub(crate) fn install() {
    INSTALLED.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let _ = panic::catch_unwind(AssertUnwindSafe(|| {
                let target = panic_log_target(super::current());
                let location = info.location().map(|loc| (loc.file(), loc.line(), loc.column()));
                let backtrace_raw = Backtrace::force_capture().to_string();
                let backtrace = summarize_backtrace(&backtrace_raw, MAX_BACKTRACE_FRAMES, MAX_BACKTRACE_CHARS);
                let line = format_panic_line(
                    &now_text(),
                    env!("CARGO_PKG_VERSION"),
                    std::thread::current().name(),
                    location,
                    payload_summary(info.payload()),
                    backtrace.as_deref(),
                );
                append_capped(&target, &line);
            }));
            previous(info);
        }));
    });
}

fn panic_log_target(home: Option<&Path>) -> PathBuf {
    match home {
        Some(dir) => dir.join(FILE_NAME),
        None => std::env::temp_dir().join(EARLY_FILE_NAME),
    }
}

pub(crate) fn now_text() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S%:z").to_string()
}

pub(crate) fn append_capped(path: &Path, line: &str) {
    if fs::metadata(path).is_ok_and(|metadata| metadata.len() > MAX_BYTES) {
        if let Ok(bytes) = fs::read(path) {
            let half = bytes.len() / 2;
            let cut = bytes
                .get(half..)
                .and_then(|tail| tail.iter().position(|&byte| byte == b'\n'))
                .map_or(bytes.len(), |at| half + at + 1);
            let _ = fs::write(path, bytes.get(cut..).unwrap_or_default());
        }
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

pub(crate) fn latest_crash_log(home: &Path) -> Option<PathBuf> {
    let frontend_log_path = home.join(super::frontend_log::FILE_NAME);
    let candidates = [
        home.join(FILE_NAME),
        home.join(crate::webview_recovery::FILE_NAME),
        frontend_log_path.clone(),
        home.join(crate::plugin_kernel::host_log::FILE_NAME),
    ];
    let mut chosen: Option<(PathBuf, Option<SystemTime>)> = None;
    for candidate in candidates {
        let Ok(metadata) = fs::metadata(&candidate) else { continue };
        if !metadata.is_file() || metadata.len() == 0 {
            continue;
        }
        if candidate == frontend_log_path && !super::frontend_log::has_real_errors(&candidate) {
            continue;
        }
        let modified = metadata.modified().ok();
        let replace = match &chosen {
            None => true,
            Some((_, previous)) => modified > *previous,
        };
        if replace {
            chosen = Some((candidate, modified));
        }
    }
    chosen.map(|(path, _)| path)
}

fn payload_summary(payload: &(dyn Any + Send)) -> &str {
    if let Some(text) = payload.downcast_ref::<&str>() {
        text
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.as_str()
    } else {
        "non-string panic payload"
    }
}

pub(crate) fn sanitize_single_line(raw: &str, max_chars: usize) -> String {
    let redacted = redact_sensitive(raw);
    collapse_single_line(&redacted, max_chars)
}

fn collapse_single_line(raw: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    let mut pending_space = false;
    let mut truncated = false;
    for ch in raw.chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            if count + 1 > max_chars {
                truncated = true;
                break;
            }
            out.push(' ');
            count += 1;
            pending_space = false;
        }
        if count >= max_chars {
            truncated = true;
            break;
        }
        out.push(ch);
        count += 1;
    }
    if out.is_empty() {
        return "-".to_string();
    }
    if truncated {
        out.push_str("...");
    }
    out
}

fn is_noise_frame(symbol: &str) -> bool {
    const NOISE: &[&str] = &[
        "std::backtrace::",
        "std::panicking::",
        "core::panicking::",
        "std::sys::backtrace::",
        "rust_begin_unwind",
        "__rust_start_panic",
        "panic_unwind::",
        "home_dir::panic_log::",
    ];
    NOISE.iter().any(|needle| symbol.contains(needle))
}

fn strip_rust_symbol_hash(symbol: &str) -> &str {
    if let Some((head, tail)) = symbol.rsplit_once("::h") {
        if tail.len() == 16 && tail.bytes().all(|b| b.is_ascii_hexdigit()) {
            return head;
        }
    }
    symbol
}

fn compact_at(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix("at ")?.trim();
    if rest.is_empty() {
        return None;
    }
    let normalized = rest.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').filter(|part| !part.is_empty()).collect();
    let tail = if parts.len() > 2 {
        parts[parts.len() - 2..].join("/")
    } else {
        normalized
    };
    Some(tail)
}

fn summarize_backtrace(raw: &str, max_frames: usize, max_chars: usize) -> Option<String> {
    let mut frames: Vec<String> = Vec::new();
    let lines: Vec<&str> = raw.lines().collect();
    let mut i = 0;
    while i < lines.len() && frames.len() < max_frames {
        let trimmed = lines[i].trim();
        let Some((num, rest)) = trimmed.split_once(':') else {
            i += 1;
            continue;
        };
        if num.is_empty() || !num.bytes().all(|b| b.is_ascii_digit()) {
            i += 1;
            continue;
        }
        let symbol = strip_rust_symbol_hash(rest.trim());
        let at = lines.get(i + 1).and_then(|next| compact_at(next));
        if at.is_some() {
            i += 2;
        } else {
            i += 1;
        }
        if symbol.is_empty() || is_noise_frame(symbol) {
            continue;
        }
        let entry = match at {
            Some(loc) => format!("{symbol}@{loc}"),
            None => symbol.to_string(),
        };
        frames.push(entry);
    }
    if frames.is_empty() {
        return None;
    }
    let joined = frames.join(" <- ");
    let cleaned = sanitize_single_line(&joined, max_chars);
    (cleaned != "-").then_some(cleaned)
}

fn format_panic_line(
    time: &str,
    version: &str,
    thread: Option<&str>,
    location: Option<(&str, u32, u32)>,
    summary: &str,
    backtrace: Option<&str>,
) -> String {
    let thread_label = thread
        .map(|name| sanitize_single_line(name, MAX_THREAD_CHARS))
        .filter(|name| name != "-")
        .unwrap_or_else(|| "unnamed".to_string());
    let at = match location {
        Some((file, line, column)) => format!("{}:{line}:{column}", sanitize_single_line(file, 160)),
        None => "-".to_string(),
    };
    let message = sanitize_single_line(summary, MAX_SUMMARY_CHARS);
    match backtrace.map(|bt| sanitize_single_line(bt, MAX_BACKTRACE_CHARS)).filter(|bt| bt != "-") {
        Some(bt) => format!("{time} v{version} thread={thread_label} at={at} msg={message} bt={bt}\n"),
        None => format!("{time} v{version} thread={thread_label} at={at} msg={message}\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn formats_panic_line_with_redaction_truncation_and_optional_backtrace() {
        let line = format_panic_line(
            "2026-11-17 22:55:01+08:00",
            "0.3.11-beta.3",
            Some("clipboard\nworker"),
            Some(("src-tauri/src/clipboard_history/service.rs", 142, 9)),
            "index out of bounds:\r\n  token=secret123 user@example.com",
            Some("fuyu_lib::sync::run@sync/engine.rs:88 <- std::thread::spawn"),
        );
        assert_eq!(
            line,
            "2026-11-17 22:55:01+08:00 v0.3.11-beta.3 thread=clipboard worker at=src-tauri/src/clipboard_history/service.rs:142:9 msg=index out of bounds: token=[REDACTED] [REDACTED_EMAIL] bt=fuyu_lib::sync::run@sync/engine.rs:88 <- std::thread::spawn\n"
        );
        let long_msg = "汉".repeat(300);
        let truncated = format_panic_line("t", "1.0.0", None, None, &long_msg, None);
        assert_eq!(truncated, format!("t v1.0.0 thread=unnamed at=- msg={}...\n", "汉".repeat(MAX_SUMMARY_CHARS)));
        assert_eq!(format_panic_line("t", "1.0.0", Some("   "), None, "\r\n\t ", None), "t v1.0.0 thread=unnamed at=- msg=-\n");
    }

    #[test]
    fn summarizes_backtrace_skipping_runtime_prelude_and_stripping_hashes() {
        let raw = "\
   0: std::backtrace::Backtrace::force_capture::h0123456789abcdef
   1: fuyu_lib::home_dir::panic_log::install::{{closure}}::hfedcba9876543210
   2: std::panicking::rust_panic_with_hook
   3: fuyu_lib::todos::store::save::h0123456789abcdef
             at src-tauri/src/todos/store.rs:94:5
   4: fuyu_lib::lib::run::h0123456789abcdef
             at src-tauri/src/lib.rs:120:9
";
        assert_eq!(
            summarize_backtrace(raw, 12, 720).as_deref(),
            Some("fuyu_lib::todos::store::save@todos/store.rs:94:5 <- fuyu_lib::lib::run@src/lib.rs:120:9")
        );
        assert_eq!(summarize_backtrace("disabled backtrace", 12, 720), None);
    }

    #[test]
    fn early_panic_falls_back_to_temp_dir_before_home_dir_init() {
        let early = panic_log_target(None);
        assert_eq!(early.file_name().and_then(|n| n.to_str()), Some(EARLY_FILE_NAME));
        let home = Path::new("/tmp/fuyu-home");
        assert_eq!(panic_log_target(Some(home)), home.join(FILE_NAME));
    }

    #[test]
    fn append_capped_preserves_newer_half_across_multibyte_utf8_lines() {
        let dir = std::env::temp_dir().join(format!("fuyu-panic-log-utf8-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE_NAME);
        let row = format!("{}\n", "崩".repeat(33));
        fs::write(&path, row.repeat(700)).unwrap();
        assert!(fs::metadata(&path).unwrap().len() > MAX_BYTES);
        append_capped(&path, "latest-entry\n");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.len() > 20 * 1024 && (text.len() as u64) < MAX_BYTES);
        assert!(text.ends_with(&format!("{row}latest-entry\n")));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn latest_crash_log_picks_newest_across_all_four_logs() {
        let dir = std::env::temp_dir().join(format!("fuyu-crash-locate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(latest_crash_log(&dir), None);
        let frontend = dir.join(crate::home_dir::frontend_log::FILE_NAME);
        fs::write(&frontend, "2026-12-09 04:45:21-08:00 v0.3.17-beta.2 window=main kind=island-frames msg=close stack=-\n").unwrap();
        assert_eq!(latest_crash_log(&dir), None);
        let files = [
            (dir.join(crate::webview_recovery::FILE_NAME), 100),
            (dir.join(FILE_NAME), 200),
            (dir.join(crate::home_dir::frontend_log::FILE_NAME), 300),
            (dir.join(crate::plugin_kernel::host_log::FILE_NAME), 400),
        ];
        for (path, secs) in &files {
            fs::write(path, "entry\n").unwrap();
            OpenOptions::new().write(true).open(path).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(*secs)).unwrap();
            assert_eq!(latest_crash_log(&dir), Some(path.clone()));
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
