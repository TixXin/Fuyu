use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::Path,
    time::UNIX_EPOCH,
};

use super::{frontend_log, panic_log, PLUGIN_HOST_LOG, WEBVIEW_CRASH_LOG, WEBVIEW_GPU_FILE};
use fuyu_base::log_redact::redact_sensitive;

const MAX_SUMMARY_BYTES: usize = 8 * 1024;
const LINES_PER_LOG: usize = 5;
const TRUNCATED_SUFFIX: &str = "\n... (truncated)";
const LOG_FILES: &[&str] = &[
    panic_log::FILE_NAME,
    WEBVIEW_CRASH_LOG,
    frontend_log::FILE_NAME,
    PLUGIN_HOST_LOG,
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

pub struct DiagnosticMeta {
    pub version: String,
    pub os: String,
    pub arch: String,
    pub webview: String,
    pub user_home: Option<String>,
}

pub fn runtime_meta(version: &str, webview: String) -> DiagnosticMeta {
    let user_home = std::env::var("HOME").ok().or_else(|| std::env::var("USERPROFILE").ok());
    DiagnosticMeta {
        version: version.to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        webview,
        user_home,
    }
}

pub fn latest_crash_meta(home: &Path) -> (Option<String>, Option<u64>) {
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

pub fn sanitize_diagnostic_line(line: &str, user_home: Option<&str>) -> String {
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

pub fn build_diagnostic_summary(home: &Path, meta: &DiagnosticMeta) -> DiagnosticSummary {
    let gpu: GpuFile = fs::read_to_string(home.join(WEBVIEW_GPU_FILE))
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

#[cfg(test)]
#[path = "diagnostics_tests.rs"]
mod tests;
