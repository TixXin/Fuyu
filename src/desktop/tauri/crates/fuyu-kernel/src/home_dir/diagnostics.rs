use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::Path,
    time::UNIX_EPOCH,
};

use super::{credits_log, frontend_log, panic_log, visibility_log, zorder_log, PLUGIN_HOST_LOG, WEBVIEW_CRASH_LOG, WEBVIEW_GPU_FILE};
use fuyu_base::log_redact::redact_sensitive;

const MAX_SUMMARY_BYTES: usize = 8 * 1024;
const LINES_PER_LOG: usize = 5;
const TRUNCATED_SUFFIX: &str = "\n... (truncated)";
pub(super) const CRASH_LOG_FILES: &[&str] = &[
    panic_log::FILE_NAME,
    WEBVIEW_CRASH_LOG,
    frontend_log::FILE_NAME,
    PLUGIN_HOST_LOG,
];
const SUMMARY_LOG_FILES: &[&str] = &[
    panic_log::FILE_NAME,
    WEBVIEW_CRASH_LOG,
    frontend_log::FILE_NAME,
    PLUGIN_HOST_LOG,
    zorder_log::FILE_NAME,
    visibility_log::FILE_NAME,
    credits_log::FILE_NAME,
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
    for &name in CRASH_LOG_FILES {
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

fn is_path_sep(b: u8) -> bool {
    b == b'/' || b == b'\\'
}

fn consume_seps(input: &str, start: usize) -> Option<(usize, bool)> {
    let bytes = input.as_bytes();
    let mut end = start;
    let mut backslashes = 0usize;
    let mut slashes = 0usize;
    while end < bytes.len() && is_path_sep(bytes[end]) {
        if bytes[end] == b'\\' {
            backslashes += 1;
        } else {
            slashes += 1;
        }
        end += 1;
    }
    if end > start {
        Some((end, slashes == 0 && backslashes >= 2))
    } else {
        None
    }
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn decode_percent_byte(bytes: &[u8], pos: usize) -> Option<u8> {
    if pos + 2 < bytes.len() && bytes[pos] == b'%' {
        let hi = hex_val(bytes[pos + 1])?;
        let lo = hex_val(bytes[pos + 2])?;
        Some((hi << 4) | lo)
    } else {
        None
    }
}

fn match_segment(input: &str, start: usize, segment: &str) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut pos = start;
    let mut utf8_buf = [0u8; 4];
    for expected in segment.chars() {
        if let Some(actual) = input.get(pos..).and_then(|s| s.chars().next()) {
            if actual.to_lowercase().eq(expected.to_lowercase()) {
                pos += actual.len_utf8();
                continue;
            }
        }
        let encoded = expected.encode_utf8(&mut utf8_buf).as_bytes();
        let mut pct_pos = pos;
        let mut matched_pct = true;
        for &b in encoded {
            match decode_percent_byte(bytes, pct_pos) {
                Some(decoded) if encoded.len() == 1 && decoded.eq_ignore_ascii_case(&b) => {
                    pct_pos += 3;
                }
                Some(decoded) if decoded == b => {
                    pct_pos += 3;
                }
                _ => {
                    matched_pct = false;
                    break;
                }
            }
        }
        if matched_pct {
            pos = pct_pos;
        } else {
            return None;
        }
    }
    Some(pos)
}

fn match_segments(input: &str, start: usize, segments: &[&str]) -> Option<usize> {
    let (first, rest) = segments.split_first()?;
    let mut pos = match_segment(input, start, first)?;
    for seg in rest {
        let (next_pos, _) = consume_seps(input, pos)?;
        pos = match_segment(input, next_pos, seg)?;
    }
    Some(pos)
}

fn is_name_stop_char(ch: char) -> bool {
    ch == '/'
        || ch == '\\'
        || ch.is_whitespace()
        || ch.is_control()
        || matches!(
            ch,
            '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | ',' | ';' | '|' | '?' | '*' | ':' | '='
        )
}

fn is_home_end_boundary(input: &str, end: usize) -> bool {
    let Some(next_ch) = input.get(end..).and_then(|s| s.chars().next()) else {
        return true;
    };
    if is_name_stop_char(next_ch) || matches!(next_ch, '#' | '&') {
        return true;
    }
    if next_ch == '.' {
        return match input.get(end + 1..).and_then(|s| s.chars().next()) {
            None => true,
            Some(after_dot) => is_name_stop_char(after_dot),
        };
    }
    false
}

fn is_unix_root_boundary(input: &str, pos: usize) -> bool {
    if pos == 0 {
        return true;
    }
    let bytes = input.as_bytes();
    let Some(prev) = input.get(..pos).and_then(|s| s.chars().next_back()) else {
        return false;
    };
    if prev == ':' {
        return bytes.get(pos + 1) != Some(&b'/');
    }
    !prev.is_ascii_alphanumeric() && !matches!(prev, '.' | '_' | '-' | '/' | '\\' | '~' | '$')
}

fn is_url_scheme_boundary(input: &str, pos: usize) -> bool {
    pos == 0 || !input.as_bytes()[pos - 1].is_ascii_alphanumeric() && !matches!(input.as_bytes()[pos - 1], b'_' | b'-' | b'.')
}

fn consume_win32_device_prefix(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    if bytes.get(start) != Some(&b'\\') || bytes.get(start + 1) != Some(&b'\\') {
        return None;
    }
    if start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || is_path_sep(bytes[start - 1])) {
        return None;
    }
    let (marker_pos, _) = consume_seps(input, start)?;
    if !matches!(bytes.get(marker_pos), Some(b'?' | b'.')) {
        return None;
    }
    let (after_sep, _) = consume_seps(input, marker_pos + 1)?;
    Some(after_sep)
}

fn is_drive_segment(seg: &str) -> bool {
    seg.len() == 2 && seg.as_bytes()[0].is_ascii_alphabetic() && seg.as_bytes()[1] == b':'
}

fn redact_known_home(input: &str, raw_home: &str) -> String {
    let trimmed = raw_home.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return input.to_string();
    }
    let raw_segments: Vec<&str> = trimmed.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    if raw_segments.is_empty() {
        return input.to_string();
    }
    let (is_drive, is_unc, segments): (bool, bool, &[&str]) =
        if matches!(raw_segments.first(), Some(&"?" | &".")) && raw_segments.get(1).copied().is_some_and(is_drive_segment) {
            (true, false, &raw_segments[1..])
        } else if matches!(raw_segments.first(), Some(&"?"))
            && raw_segments.get(1).is_some_and(|s| s.eq_ignore_ascii_case("unc"))
            && raw_segments.len() > 2
        {
            (false, true, &raw_segments[2..])
        } else if is_drive_segment(raw_segments[0]) {
            (true, false, &raw_segments)
        } else if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
            (false, true, &raw_segments)
        } else {
            (false, false, &raw_segments)
        };

    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if is_url_scheme_boundary(input, i) && input.get(i..i + 7).is_some_and(|s| s.eq_ignore_ascii_case("file://")) {
            let mut p = i + 7;
            if !is_unc
                && input.get(p..p + 9).is_some_and(|s| s.eq_ignore_ascii_case("localhost"))
                && bytes.get(p + 9).copied().is_some_and(is_path_sep)
            {
                p += 9;
            }
            let start_pos = if is_drive || is_unc {
                consume_seps(input, p).map_or(p, |(next, _)| next)
            } else {
                consume_seps(input, p).map_or(0, |(next, _)| next)
            };
            if is_drive || is_unc || start_pos > p {
                if let Some(end) = match_segments(input, start_pos, segments).filter(|&end| is_home_end_boundary(input, end)) {
                    out.push_str("file:///~");
                    i = end;
                    continue;
                }
            }
        }

        let direct_match = if is_drive {
            if let Some(after_prefix) = consume_win32_device_prefix(input, i) {
                match_segments(input, after_prefix, segments)
            } else if i == 0 || (!bytes[i - 1].is_ascii_alphanumeric() && !matches!(bytes[i - 1], b'_' | b'-')) {
                match_segments(input, i, segments)
            } else {
                None
            }
        } else if is_unc {
            if let Some(after_prefix) = consume_win32_device_prefix(input, i) {
                if input.get(after_prefix..after_prefix + 3).is_some_and(|s| s.eq_ignore_ascii_case("unc")) {
                    consume_seps(input, after_prefix + 3).and_then(|(p, _)| match_segments(input, p, segments))
                } else {
                    None
                }
            } else if bytes.get(i) == Some(&b'\\')
                && bytes.get(i + 1) == Some(&b'\\')
                && (i == 0 || (!bytes[i - 1].is_ascii_alphanumeric() && !is_path_sep(bytes[i - 1])))
            {
                consume_seps(input, i).and_then(|(p, _)| match_segments(input, p, segments))
            } else if bytes.get(i) == Some(&b'/')
                && bytes.get(i + 1) == Some(&b'/')
                && bytes.get(i + 2) != Some(&b'/')
                && (i == 0
                    || (bytes[i - 1] != b':'
                        && !bytes[i - 1].is_ascii_alphanumeric()
                        && !is_path_sep(bytes[i - 1])
                        && !matches!(bytes[i - 1], b'_' | b'-' | b'.')))
            {
                match_segments(input, i + 2, segments)
            } else {
                None
            }
        } else if bytes[i] == b'/' && bytes.get(i + 1) != Some(&b'/') && is_unix_root_boundary(input, i) {
            match_segments(input, i + 1, segments)
        } else {
            None
        };

        if let Some(end) = direct_match.filter(|&end| is_home_end_boundary(input, end)) {
            out.push('~');
            i = end;
            continue;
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

fn is_log_stop_word(word: &str) -> bool {
    let trimmed = word.trim_end_matches('.');
    matches!(
        trimmed.to_ascii_lowercase().as_str(),
        "at" | "in" | "on" | "to" | "into" | "from" | "for" | "with" | "by" | "of" | "as"
            | "is" | "was" | "are" | "were" | "be" | "been" | "has" | "have" | "had"
            | "do" | "does" | "did" | "can" | "could" | "will" | "would" | "should"
            | "and" | "or" | "not" | "no" | "but" | "if" | "when" | "while" | "then" | "than"
            | "failed" | "fail" | "fails" | "error" | "errors" | "err" | "cannot" | "unable"
            | "missing" | "denied" | "refused" | "closed" | "crashed" | "panicked" | "aborted"
            | "invalid" | "corrupt" | "broken" | "locked" | "blocked" | "skipped" | "timeout"
            | "deleted" | "removed" | "exists" | "found" | "lost" | "see" | "via"
            | "stack" | "msg" | "kind" | "window" | "thread" | "code" | "exit" | "status" | "line" | "step"
    )
}

fn quote_before(input: &str, pos: usize) -> Option<u8> {
    if pos == 0 {
        return None;
    }
    let prev = input.as_bytes()[pos - 1];
    matches!(prev, b'"' | b'\'').then_some(prev)
}

fn scan_word_end(input: &str, start: usize) -> usize {
    match input[start..].find(is_name_stop_char) {
        Some(rel) => start + rel,
        None => input.len(),
    }
}

fn is_real_following_sep(input: &str, pos: usize, escaped_backslash: bool) -> bool {
    let bytes = input.as_bytes();
    match bytes.get(pos) {
        Some(b'/') => true,
        Some(b'\\') => {
            if matches!(bytes.get(pos + 1), Some(b'"' | b'\'')) {
                return false;
            }
            if escaped_backslash {
                bytes.get(pos + 1) == Some(&b'\\')
            } else {
                true
            }
        }
        _ => false,
    }
}

fn is_closing_quote(input: &str, pos: usize, quote: Option<u8>) -> bool {
    let Some(q) = quote else {
        return false;
    };
    let bytes = input.as_bytes();
    bytes.get(pos) == Some(&q) || (bytes.get(pos) == Some(&b'\\') && bytes.get(pos + 1) == Some(&q))
}

fn scan_username(input: &str, start: usize, quote: Option<u8>, escaped_backslash: bool) -> Option<usize> {
    let bytes = input.as_bytes();
    let end0 = scan_word_end(input, start);
    if end0 == start {
        return None;
    }
    let mut chosen_end = end0;
    let mut probe_end = end0;
    for _ in 0..2 {
        if bytes.get(probe_end) != Some(&b' ') {
            break;
        }
        let next_start = probe_end + 1;
        let next_end = scan_word_end(input, next_start);
        if next_end == next_start || next_end - next_start > 32 {
            break;
        }
        let word = &input[next_start..next_end];
        if is_log_stop_word(word) {
            break;
        }
        if is_real_following_sep(input, next_end, escaped_backslash) {
            let after_sep = consume_seps(input, next_end).map_or(next_end, |(p, _)| p);
            let numeric_fraction = word.bytes().all(|b| b.is_ascii_digit())
                && bytes.get(after_sep).is_some_and(u8::is_ascii_digit);
            if !numeric_fraction {
                chosen_end = next_end;
            }
            break;
        }
        if is_closing_quote(input, next_end, quote) {
            chosen_end = next_end;
            break;
        }
        probe_end = next_end;
    }

    if !is_real_following_sep(input, chosen_end, escaped_backslash) {
        while chosen_end > start && bytes[chosen_end - 1] == b'.' {
            chosen_end -= 1;
        }
    }
    let final_name = input.get(start..chosen_end)?;
    if final_name.is_empty() || final_name == "." || final_name == ".." || final_name == "~" {
        return None;
    }
    Some(chosen_end)
}

fn match_drive_users(input: &str, start: usize, quote: Option<u8>) -> Option<usize> {
    let bytes = input.as_bytes();
    if start + 2 >= bytes.len() || !bytes[start].is_ascii_alphabetic() || bytes[start + 1] != b':' {
        return None;
    }
    let (after_sep1, _) = consume_seps(input, start + 2)?;
    if !input.get(after_sep1..after_sep1 + 5).is_some_and(|s| s.eq_ignore_ascii_case("users")) {
        return None;
    }
    let (name_start, escaped_bs) = consume_seps(input, after_sep1 + 5)?;
    scan_username(input, name_start, quote, escaped_bs)
}

fn match_unc_share_and_user(input: &str, server: &str, share_start: usize, quote: Option<u8>) -> Option<usize> {
    let share_end = scan_word_end(input, share_start);
    if share_end == share_start {
        return None;
    }
    let share = &input[share_start..share_end];
    if share.eq_ignore_ascii_case("users") || share.eq_ignore_ascii_case("home") || share.eq_ignore_ascii_case("homes") {
        let (name_start, escaped_bs) = consume_seps(input, share_end)?;
        return scan_username(input, name_start, quote, escaped_bs);
    }
    if share.len() == 2 && share.as_bytes()[0].is_ascii_alphabetic() && share.as_bytes()[1] == b'$' {
        let (users_start, _) = consume_seps(input, share_end)?;
        if input.get(users_start..users_start + 5).is_some_and(|s| s.eq_ignore_ascii_case("users")) {
            let (name_start, escaped_bs) = consume_seps(input, users_start + 5)?;
            return scan_username(input, name_start, quote, escaped_bs);
        }
    }
    if server.eq_ignore_ascii_case("wsl$") || server.eq_ignore_ascii_case("wsl.localhost") {
        let (home_start, _) = consume_seps(input, share_end)?;
        if input.get(home_start..home_start + 4).is_some_and(|s| s.eq_ignore_ascii_case("home")) {
            let (name_start, escaped_bs) = consume_seps(input, home_start + 4)?;
            return scan_username(input, name_start, quote, escaped_bs);
        }
    }
    None
}

fn match_system_user_path_at(input: &str, i: usize) -> Option<(&'static str, usize)> {
    let bytes = input.as_bytes();
    let quote = quote_before(input, i);

    if is_url_scheme_boundary(input, i) && input.get(i..i + 7).is_some_and(|s| s.eq_ignore_ascii_case("file://")) {
        let p = i + 7;
        let after_localhost = if input.get(p..p + 9).is_some_and(|s| s.eq_ignore_ascii_case("localhost"))
            && bytes.get(p + 9).copied().is_some_and(is_path_sep)
        {
            Some(p + 9)
        } else {
            None
        };
        let base = after_localhost.unwrap_or(p);
        let after_opt_seps = consume_seps(input, base).map_or(base, |(next, _)| next);
        if let Some(end) = match_drive_users(input, after_opt_seps, quote) {
            return Some(("file:///~", end));
        }
        if let Some((dir_start, _)) = consume_seps(input, base) {
            for root in ["users", "home"] {
                if input.get(dir_start..dir_start + root.len()).is_some_and(|s| s.eq_ignore_ascii_case(root)) {
                    if let Some(end) = consume_seps(input, dir_start + root.len())
                        .and_then(|(name_start, escaped_bs)| scan_username(input, name_start, quote, escaped_bs))
                    {
                        return Some(("file:///~", end));
                    }
                }
            }
        }
        if after_localhost.is_none() {
            let host_start = consume_seps(input, p).map_or(p, |(next, _)| next);
            let host_end = scan_word_end(input, host_start);
            if host_end > host_start {
                let server = &input[host_start..host_end];
                if server != "~" {
                    if let Some(end) = consume_seps(input, host_end)
                        .and_then(|(share_start, _)| match_unc_share_and_user(input, server, share_start, quote))
                    {
                        return Some(("file:///~", end));
                    }
                }
            }
        }
    }

    if let Some(after_prefix) = consume_win32_device_prefix(input, i) {
        if input.get(after_prefix..after_prefix + 3).is_some_and(|s| s.eq_ignore_ascii_case("unc")) {
            if let Some((host_start, _)) = consume_seps(input, after_prefix + 3) {
                let host_end = scan_word_end(input, host_start);
                if host_end > host_start {
                    if let Some(end) = consume_seps(input, host_end).and_then(|(share_start, _)| {
                        match_unc_share_and_user(input, &input[host_start..host_end], share_start, quote)
                    }) {
                        return Some(("~", end));
                    }
                }
            }
        }
        if let Some(end) = match_drive_users(input, after_prefix, quote) {
            return Some(("~", end));
        }
    }

    if i == 0 || (!bytes[i - 1].is_ascii_alphanumeric() && !matches!(bytes[i - 1], b'_' | b'-')) {
        if let Some(end) = match_drive_users(input, i, quote) {
            return Some(("~", end));
        }
    }

    let unc_host_start = if bytes.get(i) == Some(&b'\\')
        && bytes.get(i + 1) == Some(&b'\\')
        && (i == 0 || (!bytes[i - 1].is_ascii_alphanumeric() && !is_path_sep(bytes[i - 1])))
    {
        consume_seps(input, i).map(|(p, _)| p)
    } else if bytes.get(i) == Some(&b'/')
        && bytes.get(i + 1) == Some(&b'/')
        && bytes.get(i + 2) != Some(&b'/')
        && (i == 0
            || (bytes[i - 1] != b':'
                && !bytes[i - 1].is_ascii_alphanumeric()
                && !is_path_sep(bytes[i - 1])
                && !matches!(bytes[i - 1], b'_' | b'-' | b'.')))
    {
        Some(i + 2)
    } else {
        None
    };
    if let Some(host_start) = unc_host_start {
        let host_end = scan_word_end(input, host_start);
        if host_end > host_start {
            let server = &input[host_start..host_end];
            if !matches!(server, "?" | "." | "~") {
                if let Some(end) = consume_seps(input, host_end)
                    .and_then(|(share_start, _)| match_unc_share_and_user(input, server, share_start, quote))
                {
                    return Some(("~", end));
                }
            }
        }
    }

    if bytes[i] == b'/' && bytes.get(i + 1) != Some(&b'/') && is_unix_root_boundary(input, i) {
        let dir_start = i + 1;
        for root in ["users", "home"] {
            if input.get(dir_start..dir_start + root.len()).is_some_and(|s| s.eq_ignore_ascii_case(root)) {
                if let Some(end) = consume_seps(input, dir_start + root.len())
                    .and_then(|(name_start, escaped_bs)| scan_username(input, name_start, quote, escaped_bs))
                {
                    return Some(("~", end));
                }
            }
        }
    }

    None
}

fn redact_user_paths(input: &str, user_home: Option<&str>) -> String {
    let step1 = match user_home.map(str::trim).filter(|value| !value.is_empty()) {
        Some(home) => redact_known_home(input, home),
        None => input.to_string(),
    };
    let bytes = step1.as_bytes();
    let mut out = String::with_capacity(step1.len());
    let mut i = 0;
    while i < bytes.len() {
        if let Some((replacement, end)) = match_system_user_path_at(&step1, i) {
            out.push_str(replacement);
            i = end;
            continue;
        }
        if let Some(ch) = step1[i..].chars().next() {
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
    for &name in SUMMARY_LOG_FILES {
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
