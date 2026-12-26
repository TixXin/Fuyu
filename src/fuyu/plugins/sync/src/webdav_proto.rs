use std::{collections::VecDeque, net::IpAddr, str::FromStr};

use crate::config::ErrorInfo;

pub const WINDOW_REQUEST_LIMIT: usize = 600;
pub const WINDOW_DURATION_MS: u64 = 30 * 60 * 1000;
pub const MAX_COOLDOWN_MS: u64 = 15 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    pub scheme: String,
    pub host: String,
    pub port: Option<u16>,
    pub path: String,
}

impl ParsedUrl {
    pub fn effective_port(&self) -> u16 {
        self.port.unwrap_or(if self.scheme == "https" { 443 } else { 80 })
    }

    pub fn origin_string(&self) -> String {
        let host_fmt = if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        match self.port {
            Some(p)
                if !((self.scheme == "https" && p == 443)
                    || (self.scheme == "http" && p == 80)) =>
            {
                format!("{}://{host_fmt}:{p}", self.scheme)
            }
            _ => format!("{}://{host_fmt}", self.scheme),
        }
    }

    pub fn to_url_string(&self) -> String {
        format!("{}{}", self.origin_string(), self.path)
    }

    pub fn same_origin(&self, other: &Self) -> bool {
        self.scheme == other.scheme
            && self.host.eq_ignore_ascii_case(&other.host)
            && self.effective_port() == other.effective_port()
    }

    pub fn join_location(&self, loc: &str) -> Option<Self> {
        let trimmed = loc.trim();
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            return parse_http_url(trimmed).ok();
        }
        if trimmed.starts_with('/') {
            let clean = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
            return Some(Self {
                scheme: self.scheme.clone(),
                host: self.host.clone(),
                port: self.port,
                path: clean.to_owned(),
            });
        }
        let base_dir = self.path.rsplit_once('/').map_or("", |(dir, _)| dir);
        let clean = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
        Some(Self {
            scheme: self.scheme.clone(),
            host: self.host.clone(),
            port: self.port,
            path: format!("{base_dir}/{clean}"),
        })
    }
}

pub fn parse_http_url(raw: &str) -> Result<ParsedUrl, ErrorInfo> {
    let trimmed = raw.trim();
    let (scheme, rest) = trimmed.split_once("://").ok_or(ErrorInfo::WebdavUrl)?;
    let scheme_lower = scheme.to_ascii_lowercase();
    if scheme_lower != "http" && scheme_lower != "https" {
        return Err(ErrorInfo::WebdavUrl);
    }
    if rest.contains('?') || rest.contains('#') {
        return Err(ErrorInfo::WebdavUrl);
    }
    let (authority, raw_path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.contains('@') {
        return Err(ErrorInfo::WebdavUrlCreds);
    }
    if authority.is_empty() {
        return Err(ErrorInfo::WebdavUrl);
    }
    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let (v6, after) = bracketed.split_once(']').ok_or(ErrorInfo::WebdavUrl)?;
        let port = if let Some(p_str) = after.strip_prefix(':') {
            Some(p_str.parse::<u16>().map_err(|_| ErrorInfo::WebdavUrl)?)
        } else if after.is_empty() {
            None
        } else {
            return Err(ErrorInfo::WebdavUrl);
        };
        (v6.to_ascii_lowercase(), port)
    } else if let Some((h, p_str)) = authority.rsplit_once(':') {
        let port = p_str.parse::<u16>().map_err(|_| ErrorInfo::WebdavUrl)?;
        (h.to_ascii_lowercase(), Some(port))
    } else {
        (authority.to_ascii_lowercase(), None)
    };
    if host.is_empty() || host.chars().any(char::is_whitespace) {
        return Err(ErrorInfo::WebdavUrl);
    }
    Ok(ParsedUrl {
        scheme: scheme_lower,
        host,
        port,
        path: raw_path.to_owned(),
    })
}

pub fn is_local_or_private_host(host: &str) -> bool {
    let stripped = host.trim().trim_start_matches('[').trim_end_matches(']');
    if stripped.is_empty() {
        return false;
    }
    if stripped.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if let Ok(ip) = IpAddr::from_str(stripped) {
        return match ip {
            IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
            IpAddr::V6(v6) => {
                v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local()
            }
        };
    }
    let lower = stripped.to_ascii_lowercase();
    !lower.contains('.')
        || lower.ends_with(".local")
        || lower.ends_with(".lan")
        || lower.ends_with(".home.arpa")
        || lower.ends_with(".internal")
}

pub fn normalize_webdav_url(raw: &str) -> Result<ParsedUrl, ErrorInfo> {
    let mut parsed = parse_http_url(raw)?;
    match parsed.scheme.as_str() {
        "https" => {}
        "http" if is_local_or_private_host(&parsed.host) => {}
        _ => return Err(ErrorInfo::WebdavScheme),
    }
    if parsed.host.eq_ignore_ascii_case("dav.jianguoyun.com") {
        let segments = decoded_segments(&parsed.path);
        if segments.is_empty()
            || (segments.len() == 1 && segments[0].eq_ignore_ascii_case("dav"))
        {
            return Err(ErrorInfo::WebdavNutstoreRoot);
        }
    }
    if !parsed.path.ends_with('/') {
        parsed.path.push('/');
    }
    Ok(parsed)
}

pub fn clean_webdav_url(raw: &str) -> Result<String, ErrorInfo> {
    let _ = normalize_webdav_url(raw)?;
    let trimmed = raw.trim();
    if trimmed.ends_with('/') {
        Ok(trimmed.to_owned())
    } else {
        Ok(format!("{trimmed}/"))
    }
}

pub fn percent_decode_str(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'%' && idx + 2 < bytes.len() {
            let hi = (bytes[idx + 1] as char).to_digit(16);
            let lo = (bytes[idx + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                idx += 3;
                continue;
            }
        }
        out.push(bytes[idx]);
        idx += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn percent_encode_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for &b in segment.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn decoded_segments(path: &str) -> Vec<String> {
    percent_decode_str(path)
        .split('/')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn extract_href_path(href: &str) -> (String, bool) {
    let trimmed = href.trim();
    let raw_path = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        parse_http_url(trimmed).map(|u| u.path).unwrap_or_default()
    } else {
        trimmed
            .split(['?', '#'])
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    let trailing_slash = raw_path.ends_with('/');
    (percent_decode_str(&raw_path), trailing_slash)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DavEntry {
    pub href: String,
    pub is_collection: bool,
    pub etag: Option<String>,
}

#[derive(Default)]
struct PropStatDraft {
    is_collection: bool,
    etag: Option<String>,
    status_code: Option<u16>,
}

impl PropStatDraft {
    fn is_ok(&self) -> bool {
        self.status_code.is_none_or(|code| (200..300).contains(&code))
    }
}

fn parse_http_status_line(line: &str) -> Option<u16> {
    let mut parts = line.split_whitespace();
    let first = parts.next()?;
    if first.starts_with("HTTP/") {
        parts.next()?.parse().ok()
    } else {
        first.parse().ok()
    }
}

fn decode_xml_entities(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let entity = &after[..semi];
            match entity {
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "amp" => out.push('&'),
                "quot" => out.push('"'),
                "apos" => out.push('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    if let Some(ch) = u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                    {
                        out.push(ch);
                    }
                }
                _ if entity.starts_with('#') => {
                    if let Some(ch) = entity[1..].parse::<u32>().ok().and_then(char::from_u32) {
                        out.push(ch);
                    }
                }
                _ => {}
            }
            rest = &after[semi + 1..];
        } else {
            out.push('&');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn local_xml_name(tag_head: &str) -> String {
    let token = tag_head.split_whitespace().next().unwrap_or("");
    let local = token.rsplit_once(':').map_or(token, |(_, name)| name);
    local.to_ascii_lowercase()
}

pub fn parse_multistatus(xml: &str) -> Option<Vec<DavEntry>> {
    let mut saw_multistatus = false;
    let mut entries = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut current: Option<DavEntry> = None;
    let mut propstat: Option<PropStatDraft> = None;
    let mut response_status: Option<u16> = None;
    let mut direct_collection = false;
    let mut direct_etag: Option<String> = None;
    let mut text = String::new();

    let mut cursor = xml;
    while let Some(lt) = cursor.find('<') {
        if lt > 0 {
            text.push_str(&decode_xml_entities(&cursor[..lt]));
        }
        let after_lt = &cursor[lt + 1..];
        if let Some(cdata) = after_lt.strip_prefix("![CDATA[") {
            let end = cdata.find("]]>")?;
            text.push_str(&cdata[..end]);
            cursor = &cdata[end + 3..];
            continue;
        }
        if let Some(comment) = after_lt.strip_prefix("!--") {
            let end = comment.find("-->")?;
            cursor = &comment[end + 3..];
            continue;
        }
        if after_lt.starts_with('?') || after_lt.starts_with('!') {
            let gt = after_lt.find('>')?;
            cursor = &after_lt[gt + 1..];
            continue;
        }
        let gt = after_lt.find('>')?;
        let tag_content = after_lt[..gt].trim();
        cursor = &after_lt[gt + 1..];

        if let Some(closing) = tag_content.strip_prefix('/') {
            let name = local_xml_name(closing.trim());
            let popped = stack.pop().unwrap_or_default();
            if popped != name {
                return None;
            }
            let parent = stack.last().map(String::as_str);
            match (name.as_str(), parent) {
                ("href", Some("response")) => {
                    if let Some(entry) = current.as_mut()
                        && entry.href.is_empty()
                    {
                        entry.href = text.trim().to_owned();
                    }
                }
                ("collection", _) if stack.iter().any(|open| open == "resourcetype") => {
                    if let Some(ps) = propstat.as_mut() {
                        ps.is_collection = true;
                    } else if current.is_some() {
                        direct_collection = true;
                    }
                }
                ("getetag", _) => {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        if let Some(ps) = propstat.as_mut() {
                            ps.etag = Some(trimmed.to_owned());
                        } else if current.is_some() {
                            direct_etag = Some(trimmed.to_owned());
                        }
                    }
                }
                ("status", Some("propstat")) => {
                    if let Some(ps) = propstat.as_mut() {
                        ps.status_code = parse_http_status_line(text.trim());
                    }
                }
                ("status", Some("response")) => {
                    response_status = parse_http_status_line(text.trim());
                }
                ("propstat", _) => {
                    if let (Some(entry), Some(ps)) = (current.as_mut(), propstat.take())
                        && ps.is_ok()
                    {
                        entry.is_collection |= ps.is_collection;
                        if entry.etag.is_none() {
                            entry.etag = ps.etag;
                        }
                    }
                }
                ("response", _) => {
                    if let Some(mut entry) = current.take()
                        && response_status.is_none_or(|code| (200..300).contains(&code))
                    {
                        entry.is_collection |= direct_collection;
                        if entry.etag.is_none() {
                            entry.etag = direct_etag.take();
                        }
                        if !entry.href.is_empty() {
                            entries.push(entry);
                        }
                    }
                }
                _ => {}
            }
            text.clear();
        } else if let Some(empty_head) = tag_content.strip_suffix('/') {
            let name = local_xml_name(empty_head.trim());
            if name == "multistatus" {
                saw_multistatus = true;
            } else if name == "collection" && stack.iter().any(|open| open == "resourcetype") {
                if let Some(ps) = propstat.as_mut() {
                    ps.is_collection = true;
                } else if current.is_some() {
                    direct_collection = true;
                }
            }
        } else {
            let name = local_xml_name(tag_content);
            if name == "multistatus" {
                saw_multistatus = true;
            } else if name == "response" {
                current = Some(DavEntry::default());
                response_status = None;
                direct_collection = false;
                direct_etag = None;
            } else if name == "propstat" && current.is_some() {
                propstat = Some(PropStatDraft::default());
            }
            stack.push(name);
            text.clear();
        }
    }
    (saw_multistatus && stack.is_empty()).then_some(entries)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EtagToken {
    pub raw: String,
    pub bare: String,
    pub weak: bool,
}

impl EtagToken {
    pub fn parse(value: &str) -> Option<Self> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return None;
        }
        let (weak, rest) = if let Some(rest) = trimmed
            .strip_prefix("W/")
            .or_else(|| trimmed.strip_prefix("w/"))
        {
            (true, rest.trim())
        } else {
            (false, trimmed)
        };
        let bare = rest
            .strip_prefix('"')
            .and_then(|inner| inner.strip_suffix('"'))
            .unwrap_or(rest)
            .trim();
        if bare.is_empty() {
            return None;
        }
        Some(Self {
            raw: trimmed.to_owned(),
            bare: bare.to_owned(),
            weak,
        })
    }

    pub fn if_match_candidates(&self) -> Vec<String> {
        if self.weak {
            return Vec::new();
        }
        let quoted = format!("\"{}\"", self.bare);
        if self.raw.starts_with('"') && self.raw.ends_with('"') {
            vec![quoted, self.bare.clone()]
        } else {
            vec![self.bare.clone(), quoted]
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RateBudget {
    pub timestamps_ms: VecDeque<u64>,
    pub cooldown_until_ms: Option<u64>,
    pub limit: usize,
}

impl RateBudget {
    pub fn new() -> Self {
        Self::with_limit(WINDOW_REQUEST_LIMIT)
    }

    pub fn with_limit(limit: usize) -> Self {
        Self {
            timestamps_ms: VecDeque::new(),
            cooldown_until_ms: None,
            limit: limit.max(1),
        }
    }

    pub fn acquire(&mut self, now_ms: u64) -> Result<(), u64> {
        if let Some(until) = self.cooldown_until_ms {
            if until > now_ms {
                return Err(until - now_ms);
            }
            self.cooldown_until_ms = None;
        }
        let cutoff = now_ms.saturating_sub(WINDOW_DURATION_MS);
        while self
            .timestamps_ms
            .front()
            .is_some_and(|&oldest| oldest <= cutoff)
        {
            self.timestamps_ms.pop_front();
        }
        if self.timestamps_ms.len() >= self.limit {
            let wait = self
                .timestamps_ms
                .front()
                .map(|&oldest| oldest.saturating_add(WINDOW_DURATION_MS).saturating_sub(now_ms))
                .unwrap_or(60_000);
            return Err(wait.max(1_000));
        }
        self.timestamps_ms.push_back(now_ms);
        Ok(())
    }

    pub fn compute_backoff_ms(retry_after_ms: Option<u64>, attempt: u32) -> u64 {
        retry_after_ms
            .unwrap_or_else(|| 250_u64.saturating_mul(1_u64 << attempt.min(6)))
            .clamp(100, MAX_COOLDOWN_MS)
    }

    pub fn set_cooldown(&mut self, now_ms: u64, duration_ms: u64) {
        let clamped = duration_ms.clamp(100, MAX_COOLDOWN_MS);
        let candidate = now_ms.saturating_add(clamped);
        self.cooldown_until_ms = Some(match self.cooldown_until_ms {
            Some(existing) if existing > candidate => existing,
            _ => candidate,
        });
    }
}
