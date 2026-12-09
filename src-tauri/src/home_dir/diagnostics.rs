use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::Path,
    time::UNIX_EPOCH,
};
use tauri::{AppHandle, Manager};

use super::{frontend_log, log_redact::redact_sensitive, panic_log};
use crate::user_error::UserError;

const MAX_SUMMARY_BYTES: usize = 8 * 1024;
const LINES_PER_LOG: usize = 5;
const TRUNCATED_SUFFIX: &str = "\n... (truncated)";
const LOG_FILES: &[&str] = &[
    panic_log::FILE_NAME,
    crate::webview_recovery::FILE_NAME,
    frontend_log::FILE_NAME,
    crate::plugin_kernel::host_log::FILE_NAME,
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticSummary {
    pub markdown: String,
    pub fingerprint: String,
    pub latest_crash_at_ms: Option<u64>,
    pub latest_log_file: Option<String>,
    pub log_files: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GpuFile {
    mode: Option<String>,
    auto_enabled: Option<bool>,
    auto_reason: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SafeModeFile {
    failures: Option<u32>,
    updated_at: Option<u64>,
}

pub(crate) struct DiagnosticMeta {
    pub(crate) version: String,
    pub(crate) os: String,
    pub(crate) arch: String,
    pub(crate) webview: String,
    pub(crate) user_home: Option<String>,
}

fn runtime_meta() -> DiagnosticMeta {
    let webview = tauri::webview_version().unwrap_or_else(|_| "unknown".to_string());
    let user_home = std::env::var("HOME").ok().or_else(|| std::env::var("USERPROFILE").ok());
    DiagnosticMeta {
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        webview,
        user_home,
    }
}

pub(crate) fn latest_crash_meta(home: &Path) -> (Option<String>, Option<u64>) {
    let mut latest: Option<(String, u64)> = None;
    for &name in LOG_FILES {
        let path = home.join(name);
        let Ok(metadata) = fs::metadata(&path) else { continue };
        if !metadata.is_file() || metadata.len() == 0 {
            continue;
        }
        if name == frontend_log::FILE_NAME && !frontend_log::has_real_errors(&path) {
            continue;
        }
        let modified_ms = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .and_then(|dur| u64::try_from(dur.as_millis()).ok())
            .unwrap_or(0);
        let replace = match &latest {
            None => true,
            Some((_, prev)) => modified_ms > *prev,
        };
        if replace {
            latest = Some((name.to_string(), modified_ms));
        }
    }
    match latest {
        Some((name, ms)) => (Some(name), (ms > 0).then_some(ms)),
        None => (None, None),
    }
}

fn replace_case_insensitive_prefix(input: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return input.to_string();
    }
    let lower_in = input.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    if lower_in.len() != input.len() || lower_needle.len() != needle.len() {
        return input.replace(needle, replacement);
    }
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(pos) = lower_in[cursor..].find(&lower_needle) {
        let abs = cursor + pos;
        out.push_str(&input[cursor..abs]);
        out.push_str(replacement);
        cursor = abs + needle.len();
    }
    out.push_str(&input[cursor..]);
    out
}

fn redact_user_paths(input: &str, user_home: Option<&str>) -> String {
    let mut out = input.to_string();
    if let Some(home) = user_home.map(str::trim).filter(|value| !value.is_empty()) {
        let trimmed = home.trim_end_matches(['/', '\\']);
        if !trimmed.is_empty() {
            let forward = trimmed.replace('\\', "/");
            let backward = trimmed.replace('/', "\\");
            out = replace_case_insensitive_prefix(&out, &forward, "~");
            if backward != forward {
                out = replace_case_insensitive_prefix(&out, &backward, "~");
            }
        }
    }
    out = redact_generic_user_segment(&out, "/Users/", '/');
    out = redact_generic_user_segment(&out, "/home/", '/');
    out = redact_windows_users_segment(&out);
    out
}

fn redact_generic_user_segment(input: &str, prefix: &str, sep: char) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(pos) = input[cursor..].find(prefix) {
        let abs = cursor + pos;
        let name_start = abs + prefix.len();
        let rest = &input[name_start..];
        let name_len = rest
            .find(|ch: char| ch == sep || ch.is_whitespace() || matches!(ch, '"' | '\'' | ')' | ']' | ',' | ';' | ':'))
            .unwrap_or(rest.len());
        if name_len > 0 {
            out.push_str(&input[cursor..abs]);
            out.push('~');
            cursor = name_start + name_len;
        } else {
            out.push_str(&input[cursor..name_start]);
            cursor = name_start;
        }
    }
    out.push_str(&input[cursor..]);
    out
}

fn redact_windows_users_segment(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        let matched_sep = if i + 9 <= bytes.len() && bytes[i].is_ascii_alphabetic() && bytes[i + 1] == b':' {
            let slice = &input[i + 2..i + 9];
            if slice.eq_ignore_ascii_case(r"\Users\") {
                Some('\\')
            } else if slice.eq_ignore_ascii_case("/Users/") {
                Some('/')
            } else {
                None
            }
        } else {
            None
        };
        if let Some(sep) = matched_sep {
            let name_start = i + 9;
            let rest = &input[name_start..];
            let name_len = rest
                .find(|ch: char| ch == sep || ch.is_whitespace() || matches!(ch, '"' | '\'' | ')' | ']' | ',' | ';' | ':'))
                .unwrap_or(rest.len());
            if name_len > 0 {
                out.push('~');
                i = name_start + name_len;
                continue;
            }
        }
        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

pub(crate) fn sanitize_diagnostic_line(line: &str, user_home: Option<&str>) -> String {
    let without_secrets = redact_sensitive(line.trim_end_matches(['\r', '\n']));
    redact_user_paths(&without_secrets, user_home)
}

fn read_tail_lines(path: &Path, count: usize, user_home: Option<&str>, skip_non_errors: bool) -> Vec<String> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut non_empty: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty() && (!skip_non_errors || !frontend_log::is_non_error_line(line)))
        .collect();
    if non_empty.len() > count {
        non_empty = non_empty.split_off(non_empty.len() - count);
    }
    non_empty
        .into_iter()
        .map(|line| sanitize_diagnostic_line(line, user_home))
        .collect()
}

fn truncate_utf8_bytes(text: String, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text;
    }
    let keep = max_bytes.saturating_sub(TRUNCATED_SUFFIX.len());
    let mut end = keep.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = text[..end].to_string();
    out.push_str(TRUNCATED_SUFFIX);
    out
}

pub(crate) fn build_diagnostic_summary(home: &Path, meta: &DiagnosticMeta) -> DiagnosticSummary {
    let gpu: GpuFile = fs::read_to_string(home.join(crate::webview_gpu::FILE_NAME))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let safe: SafeModeFile = fs::read_to_string(home.join("plugins-v3").join("safe-mode.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();

    let gpu_mode = gpu.mode.as_deref().unwrap_or("auto");
    let safe_failures = safe.failures.unwrap_or(0);
    let fingerprint = format!(
        "FuyuDiag v{} {}-{} gpu={} safe={}",
        meta.version, meta.os, meta.arch, gpu_mode, safe_failures
    );

    let (latest_log_file, latest_crash_at_ms) = latest_crash_meta(home);
    let mut included_logs = Vec::new();

    let mut md = String::new();
    md.push_str(&format!("`{fingerprint}`\n\n"));
    md.push_str("## Environment\n");
    md.push_str(&format!("- App: Fuyu v{}\n", meta.version));
    md.push_str(&format!("- OS: {} ({})\n", meta.os, meta.arch));
    md.push_str(&format!("- WebView: {}\n", sanitize_diagnostic_line(&meta.webview, meta.user_home.as_deref())));
    let gpu_detail = match (gpu.auto_enabled.unwrap_or(false), gpu.auto_reason.as_deref()) {
        (true, Some(reason)) => format!("{gpu_mode} (auto: {})", sanitize_diagnostic_line(reason, meta.user_home.as_deref())),
        (true, None) => format!("{gpu_mode} (auto)"),
        _ => gpu_mode.to_string(),
    };
    md.push_str(&format!("- GPU mode: {gpu_detail}\n"));
    let safe_detail = match safe.updated_at {
        Some(updated) if safe_failures > 0 => format!("failures={safe_failures}, updatedAt={updated}"),
        _ => format!("failures={safe_failures}"),
    };
    md.push_str(&format!("- Plugin safe mode: {safe_detail}\n"));

    md.push_str("\n## Recent Logs (last 5 lines each)\n");
    for &name in LOG_FILES {
        let lines = read_tail_lines(&home.join(name), LINES_PER_LOG, meta.user_home.as_deref(), name == frontend_log::FILE_NAME);
        if lines.is_empty() {
            continue;
        }
        included_logs.push(name.to_string());
        md.push_str(&format!("\n### {name}\n```text\n"));
        for line in lines {
            md.push_str(&line);
            md.push('\n');
        }
        md.push_str("```\n");
    }
    if included_logs.is_empty() {
        md.push_str("- (none)\n");
    }

    DiagnosticSummary {
        markdown: truncate_utf8_bytes(md, MAX_SUMMARY_BYTES),
        fingerprint,
        latest_crash_at_ms,
        latest_log_file,
        log_files: included_logs,
    }
}

#[tauri::command]
pub async fn collect_diagnostic_summary(app: AppHandle) -> Result<DiagnosticSummary, UserError> {
    let home = super::fuyu_home(app.path())
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?;
    let meta = runtime_meta();
    tauri::async_runtime::spawn_blocking(move || build_diagnostic_summary(&home, &meta))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))
}

fn copy_text_native(text: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        if crate::macos::pasteboard::write_text(&text) {
            Ok(())
        } else {
            Err("Could not write text to the macOS pasteboard.".to_string())
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut clipboard = arboard::Clipboard::new()
            .map_err(|error| format!("Could not open the clipboard: {error}"))?;
        clipboard
            .set_text(text)
            .map_err(|error| format!("Could not write the clipboard: {error}"))
    }
}

#[tauri::command]
pub async fn write_diagnostic_clipboard(text: String) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }
    tauri::async_runtime::spawn_blocking(move || copy_text_native(text))
        .await
        .map_err(|error| format!("Could not finish copying text: {error}"))?
}

#[cfg(test)]
mod tests {
    use super::{build_diagnostic_summary, sanitize_diagnostic_line, DiagnosticMeta, MAX_SUMMARY_BYTES};
    use std::fs;

    fn sample_meta(user_home: Option<&str>) -> DiagnosticMeta {
        DiagnosticMeta {
            version: "0.3.16-beta.10".into(),
            os: "macos".into(),
            arch: "aarch64".into(),
            webview: "WebKit 620.1".into(),
            user_home: user_home.map(str::to_string),
        }
    }

    #[test]
    fn sanitizes_user_home_paths_tokens_and_emails() {
        let unix = sanitize_diagnostic_line(
            "err at /Users/alice/.fuyu/plugins-v3/x.mjs token=secret123 alice@example.com",
            Some("/Users/alice"),
        );
        assert_eq!(unix, "err at ~/.fuyu/plugins-v3/x.mjs token=[REDACTED] [REDACTED_EMAIL]");

        let win = sanitize_diagnostic_line(
            r"panic in C:\Users\Bob\AppData\Roaming\Fuyu\crash.log Authorization: Bearer abc.def",
            None,
        );
        assert_eq!(win, r"panic in ~\AppData\Roaming\Fuyu\crash.log Authorization: Bearer [REDACTED]");
    }

    #[test]
    fn collects_environment_gpu_safe_mode_and_last_five_lines_of_each_log() {
        let root = std::env::temp_dir().join(format!("fuyu-diag-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("plugins-v3")).unwrap();
        fs::write(
            root.join("webview-gpu.json"),
            r#"{"mode":"warp","autoEnabled":true,"autoReason":"gpu-process-exited"}"#,
        )
        .unwrap();
        fs::write(root.join("plugins-v3/safe-mode.json"), r#"{"failures":2,"updatedAt":1700000000}"#).unwrap();

        let seven_lines = (1..=7)
            .map(|n| format!("line-{n} /Users/alice/work/app.rs api_key=sk-proj-1234567890abcdef"))
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(root.join("crash.log"), &seven_lines).unwrap();
        fs::write(root.join("plugin-host-errors.log"), "host down user@qq.com\n").unwrap();

        let summary = build_diagnostic_summary(&root, &sample_meta(Some("/Users/alice")));
        assert_eq!(summary.fingerprint, "FuyuDiag v0.3.16-beta.10 macos-aarch64 gpu=warp safe=2");
        assert!(summary.latest_crash_at_ms.is_some());
        assert!(summary.log_files.contains(&"crash.log".to_string()));
        assert!(summary.log_files.contains(&"plugin-host-errors.log".to_string()));
        assert!(!summary.markdown.contains("line-2"));
        assert!(summary.markdown.contains("line-3 ~/work/app.rs api_key=[REDACTED]"));
        assert!(summary.markdown.contains("host down [REDACTED_EMAIL]"));
        assert!(!summary.markdown.contains("alice"));
        assert!(!summary.markdown.contains("sk-proj-"));
        assert!(summary.markdown.len() <= MAX_SUMMARY_BYTES);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn truncates_oversized_summary_cleanly_on_utf8_boundary() {
        let root = std::env::temp_dir().join(format!("fuyu-diag-cap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let huge_line = "中文错误".repeat(800);
        let content = format!("{huge_line}\n{huge_line}\n{huge_line}\n{huge_line}\n{huge_line}\n");
        fs::write(root.join("frontend-errors.log"), content).unwrap();

        let summary = build_diagnostic_summary(&root, &sample_meta(None));
        assert!(summary.markdown.len() <= MAX_SUMMARY_BYTES);
        assert!(summary.markdown.ends_with("... (truncated)"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ignores_dev_island_frames_lines_in_frontend_errors_log() {
        let root = std::env::temp_dir().join(format!("fuyu-diag-frames-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let probe_line = "2026-12-09 04:45:21-08:00 v0.3.17-beta.2 window=main kind=island-frames msg=close shell=555/147..42 stack=-\n";
        fs::write(root.join("frontend-errors.log"), probe_line).unwrap();

        let probe_only = build_diagnostic_summary(&root, &sample_meta(None));
        assert_eq!(probe_only.latest_crash_at_ms, None);
        assert_eq!(probe_only.latest_log_file, None);
        assert!(!probe_only.log_files.contains(&"frontend-errors.log".to_string()));
        assert!(!probe_only.markdown.contains("kind=island-frames"));

        let real_line = "2026-12-09 04:45:22-08:00 v0.3.17-beta.2 window=main kind=render msg=TypeError: boom stack=at App\n";
        fs::write(root.join("frontend-errors.log"), format!("{probe_line}{real_line}{probe_line}")).unwrap();

        let mixed = build_diagnostic_summary(&root, &sample_meta(None));
        assert!(mixed.latest_crash_at_ms.is_some());
        assert_eq!(mixed.latest_log_file.as_deref(), Some("frontend-errors.log"));
        assert!(mixed.log_files.contains(&"frontend-errors.log".to_string()));
        assert!(mixed.markdown.contains("TypeError: boom"));
        assert!(!mixed.markdown.contains("kind=island-frames"));

        let _ = fs::remove_dir_all(&root);
    }
}
