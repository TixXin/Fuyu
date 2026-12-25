use fuyu_plugin::view::Span;
use serde::{Deserialize, Serialize};

pub const BROWSERS: [Browser; 3] = [Browser::Chrome, Browser::Edge, Browser::Brave];
pub const MAX_ROWS: usize = 300;
pub const MAX_LIST_BYTES: usize = 800_000;
pub const MAX_DEPTH: usize = 40;

const CHROME_EPOCH_MS: i128 = -11_644_473_600_000;
const MAX_UNIX_MS: i128 = 253_402_300_799_999;
const DAY_MS: i64 = 86_400_000;
const MAX_ID_BYTES: usize = 180;
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Browser {
    Chrome,
    Edge,
    Brave,
}

impl Browser {
    pub fn id(self) -> &'static str {
        match self {
            Self::Chrome => "chrome",
            Self::Edge => "edge",
            Self::Brave => "brave",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Chrome => "Chrome",
            Self::Edge => "Edge",
            Self::Brave => "Brave",
        }
    }

    fn windows_subpath(self) -> &'static str {
        match self {
            Self::Chrome => "Google/Chrome/User Data",
            Self::Edge => "Microsoft/Edge/User Data",
            Self::Brave => "BraveSoftware/Brave-Browser/User Data",
        }
    }

    fn mac_subpath(self) -> &'static str {
        match self {
            Self::Chrome => "Google/Chrome",
            Self::Edge => "Microsoft Edge",
            Self::Brave => "BraveSoftware/Brave-Browser",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    pub id: String,
    pub title: String,
    pub url: String,
    pub folder: Vec<String>,
    pub browser: Browser,
    pub profile: String,
    pub added_at: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fitted {
    pub order: Vec<usize>,
    pub groups: Vec<(Browser, u32)>,
    pub total_matched: usize,
    pub capped: bool,
}

fn clean_root(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() && normalized.starts_with('/') {
        "/".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub fn profile_roots(system: &str, home: Option<&str>, local_data: Option<&str>) -> Vec<(Browser, String)> {
    match system {
        "windows" => {
            let Some(base) = local_data.map(clean_root).filter(|path| !path.is_empty()) else {
                return Vec::new();
            };
            BROWSERS.into_iter().map(|browser| (browser, format!("{base}/{}", browser.windows_subpath()))).collect()
        }
        "macos" => {
            let Some(base) = home.map(clean_root).filter(|path| !path.is_empty()) else {
                return Vec::new();
            };
            BROWSERS
                .into_iter()
                .map(|browser| (browser, format!("{base}/Library/Application Support/{}", browser.mac_subpath())))
                .collect()
        }
        _ => Vec::new(),
    }
}

pub fn is_profile_dir(name: &str) -> bool {
    if name == "Default" {
        return true;
    }
    name.strip_prefix("Profile ").is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()))
}

pub fn chrome_time(raw: &str) -> Option<i64> {
    if raw.is_empty() || raw == "0" || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let micros: u128 = raw.parse().ok()?;
    let ms_since_1601 = i128::try_from(micros / 1_000).ok()?;
    let unix_ms = CHROME_EPOCH_MS.checked_add(ms_since_1601)?;
    if !(CHROME_EPOCH_MS..=MAX_UNIX_MS).contains(&unix_ms) {
        return None;
    }
    i64::try_from(unix_ms).ok()
}

fn strip_web_scheme(value: &str) -> Option<&str> {
    if value.len() < 8 {
        return None;
    }
    if value.get(..7).is_some_and(|prefix| prefix.eq_ignore_ascii_case("http://")) {
        return Some(&value[7..]);
    }
    if value.get(..8).is_some_and(|prefix| prefix.eq_ignore_ascii_case("https://")) {
        return Some(&value[8..]);
    }
    None
}

fn valid_port(port: &str) -> bool {
    !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()) && port.parse::<u16>().is_ok()
}

pub fn is_web_link(value: &str) -> bool {
    let Some(rest) = strip_web_scheme(value) else {
        return false;
    };
    if value.bytes().any(|byte| byte <= 0x20 || byte == 0x7f) {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, right)| right);
    if host_port.is_empty() {
        return false;
    }
    if let Some(after_open) = host_port.strip_prefix('[') {
        let Some((inside, tail)) = after_open.split_once(']') else {
            return false;
        };
        if inside.is_empty() || !inside.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b':' || byte == b'.') {
            return false;
        }
        return tail.is_empty() || tail.strip_prefix(':').is_some_and(valid_port);
    }
    let host = match host_port.rsplit_once(':') {
        Some((host, port)) => {
            if !valid_port(port) {
                return false;
            }
            host
        }
        None => host_port,
    };
    if host.is_empty() || host.contains(':') {
        return false;
    }
    !host.bytes().any(|byte| matches!(byte, b'[' | b']' | b'<' | b'>' | b'"' | b'{' | b'}' | b'|' | b'\\' | b'^' | b'`' | b'@'))
}

pub fn host_of(url: &str) -> String {
    let Some(rest) = strip_web_scheme(url) else {
        return url.to_owned();
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, right)| right);
    if host_port.is_empty() {
        return url.to_owned();
    }
    let lowered = host_port.to_ascii_lowercase();
    lowered.strip_prefix("www.").unwrap_or(&lowered).to_owned()
}

pub fn markdown_link(bookmark: &Bookmark) -> String {
    let mut title = String::with_capacity(bookmark.title.len());
    for ch in bookmark.title.chars() {
        match ch {
            '[' | ']' => {}
            '\r' | '\n' => title.push(' '),
            other => title.push(other),
        }
    }
    let mut url = String::with_capacity(bookmark.url.len());
    for ch in bookmark.url.chars() {
        match ch {
            '(' => url.push_str("%28"),
            ')' => url.push_str("%29"),
            other => url.push(other),
        }
    }
    format!("[{title}]({url})")
}

pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = y + i64::from(month <= 2);
    (year, month, day)
}

pub fn format_date(ms: i64, offset_ms: i64, locale: &str) -> String {
    let local_ms = ms.saturating_add(offset_ms);
    let (year, month, day) = civil_from_days(local_ms.div_euclid(DAY_MS));
    if locale.starts_with("zh") {
        format!("{year}年{month}月{day}日")
    } else {
        let name = MONTHS.get(month.saturating_sub(1) as usize).copied().unwrap_or("Jan");
        format!("{name} {day}, {year}")
    }
}

pub fn tokens_of(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

pub fn score_bookmark(bookmark: &Bookmark, tokens: &[String]) -> Option<u32> {
    if tokens.is_empty() {
        return Some(0);
    }
    let title = bookmark.title.to_lowercase();
    let url = bookmark.url.to_lowercase();
    let folder = bookmark.folder.join("/").to_lowercase();
    let mut score = 0_u32;
    for token in tokens {
        if title.starts_with(token) {
            score += 6;
        } else if title.contains(token) {
            score += 4;
        } else if url.contains(token) {
            score += 2;
        } else if folder.contains(token) {
            score += 1;
        } else {
            return None;
        }
    }
    Some(score)
}

pub fn search_indices(bookmarks: &[Bookmark], query: &str) -> Vec<(usize, u32)> {
    let tokens = tokens_of(query);
    let mut scored: Vec<(usize, u32)> = bookmarks
        .iter()
        .enumerate()
        .filter_map(|(idx, bookmark)| score_bookmark(bookmark, &tokens).map(|score| (idx, score)))
        .collect();
    sort_ranked(bookmarks, &mut scored);
    scored
}

pub fn sort_ranked(bookmarks: &[Bookmark], scored: &mut [(usize, u32)]) {
    scored.sort_by(|(a_idx, a_score), (b_idx, b_score)| {
        b_score
            .cmp(a_score)
            .then_with(|| bookmarks[*b_idx].added_at.unwrap_or(0).cmp(&bookmarks[*a_idx].added_at.unwrap_or(0)))
    });
}

pub fn search_bookmarks(bookmarks: &[Bookmark], query: &str) -> Vec<Bookmark> {
    search_indices(bookmarks, query).into_iter().map(|(idx, _)| bookmarks[idx].clone()).collect()
}

pub fn estimate_row_bytes(bookmark: &Bookmark) -> usize {
    let folder_bytes: usize = bookmark.folder.iter().map(String::len).sum();
    220 + bookmark.id.len() + bookmark.title.len() * 2 + bookmark.url.len() * 3 + folder_bytes
}

pub fn fit_and_group(bookmarks: &[Bookmark], ranked: &[(usize, u32)]) -> Fitted {
    let total_matched = ranked.len();
    let mut kept = Vec::with_capacity(total_matched.min(MAX_ROWS));
    let mut left = MAX_LIST_BYTES;
    let mut capped = false;
    for &(idx, _) in ranked {
        if kept.len() == MAX_ROWS {
            capped = true;
            break;
        }
        let size = estimate_row_bytes(&bookmarks[idx]);
        if size > left {
            continue;
        }
        left -= size;
        kept.push(idx);
    }
    let mut order = Vec::with_capacity(kept.len());
    let mut groups = Vec::new();
    for browser in BROWSERS {
        let before = order.len();
        for &idx in &kept {
            if bookmarks[idx].browser == browser {
                order.push(idx);
            }
        }
        let count = (order.len() - before) as u32;
        if count > 0 {
            groups.push((browser, count));
        }
    }
    Fitted { order, groups, total_matched, capped }
}

pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3))
}

pub fn make_bookmark_id(browser: Browser, profile: &str, raw_id: Option<&str>, url: &str) -> String {
    let prefix = format!("{}:{}:", browser.id(), profile);
    if let Some(raw) = raw_id
        && !raw.is_empty()
        && prefix.len() + raw.len() <= MAX_ID_BYTES
    {
        return format!("{prefix}{raw}");
    }
    let source = raw_id.filter(|raw| !raw.is_empty()).unwrap_or(url);
    format!("{prefix}h:{:016x}", fnv1a_64(source.as_bytes()))
}

pub fn cut(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let mut chars = text.chars();
    let mut out = String::new();
    for _ in 0..max_chars {
        let Some(ch) = chars.next() else {
            return text.to_owned();
        };
        out.push(ch);
    }
    if chars.next().is_none() {
        return text.to_owned();
    }
    out.pop();
    out.push('…');
    out
}

pub fn inner_folder(bookmark: &Bookmark) -> Option<&str> {
    bookmark.folder.iter().rev().find(|name| !name.is_empty()).map(String::as_str)
}

pub fn full_folder(bookmark: &Bookmark) -> String {
    bookmark.folder.iter().filter(|name| !name.is_empty()).cloned().collect::<Vec<_>>().join(" / ")
}

pub fn highlight_spans(title: &str, query: &str) -> Vec<Span> {
    let tokens = tokens_of(query);
    if tokens.is_empty() || title.is_empty() {
        return vec![Span::new(title)];
    }
    let chars: Vec<char> = title.chars().collect();
    let mut marked = vec![false; chars.len()];
    let lowered: Vec<String> = chars.iter().map(|ch| ch.to_lowercase().collect()).collect();
    let mut flat = String::new();
    let mut char_starts = Vec::with_capacity(chars.len() + 1);
    for piece in &lowered {
        char_starts.push(flat.len());
        flat.push_str(piece);
    }
    char_starts.push(flat.len());
    for token in &tokens {
        if token.is_empty() {
            continue;
        }
        let mut search_from = 0;
        while let Some(rel) = flat[search_from..].find(token.as_str()) {
            let start_byte = search_from + rel;
            let end_byte = start_byte + token.len();
            let start_idx = char_starts.partition_point(|&byte| byte < start_byte);
            let end_idx = char_starts.partition_point(|&byte| byte < end_byte).min(chars.len());
            for flag in &mut marked[start_idx..end_idx] {
                *flag = true;
            }
            search_from = end_byte;
            if search_from >= flat.len() {
                break;
            }
        }
    }
    let mut spans = Vec::new();
    let mut idx = 0;
    while idx < chars.len() {
        let is_marked = marked[idx];
        let mut end = idx + 1;
        while end < chars.len() && marked[end] == is_marked {
            end += 1;
        }
        let chunk: String = chars[idx..end].iter().collect();
        let span = if is_marked { Span::new(chunk).mark() } else { Span::new(chunk) };
        spans.push(span);
        idx = end;
    }
    spans
}
