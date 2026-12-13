use std::collections::{HashMap, HashSet};

use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};

use super::ics::CalendarEvent;
use crate::kernel::settings::{Stored, CALENDAR_PREFS_KEY};

const MAX_LIST_ENTRIES: usize = 100;
const TIMED_TODO_UID: &str = "todo:";
const SCHEDULED_TODO_UID: &str = "scheduled:";
const DEFAULT_TODO_LENGTH_MS: i64 = 30 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum CountdownScope {
    #[default]
    All,
    MeetingsOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CalendarPrefs {
    pub(crate) countdown_scope: CountdownScope,
    pub(crate) hold_minutes: i32,
    pub(crate) banner_enabled: bool,
    pub(crate) banner_minutes: u32,
    pub(crate) holiday_eve_reminder: bool,
    pub(crate) pause_media_on_join: bool,
    pub(crate) hide_declined: bool,
    pub(crate) ignore_free_in_countdown: bool,
    pub(crate) merge_duplicate_events: bool,
    pub(crate) include_timed_todos: bool,
    pub(crate) custom_meeting_domain: String,
    pub(crate) hidden_calendars: Vec<String>,
    pub(crate) no_countdown_calendars: Vec<String>,
}

impl Default for CalendarPrefs {
    fn default() -> Self {
        Self {
            countdown_scope: CountdownScope::All,
            hold_minutes: 5,
            banner_enabled: true,
            banner_minutes: 1,
            holiday_eve_reminder: true,
            pause_media_on_join: true,
            hide_declined: true,
            ignore_free_in_countdown: true,
            merge_duplicate_events: true,
            include_timed_todos: true,
            custom_meeting_domain: String::new(),
            hidden_calendars: Vec::new(),
            no_countdown_calendars: Vec::new(),
        }
    }
}

impl Stored for CalendarPrefs {
    const KEY: &'static str = CALENDAR_PREFS_KEY;
}

impl CalendarPrefs {
    pub(crate) fn normalized(mut self) -> Self {
        if !matches!(self.hold_minutes, 0 | 5 | 15 | -1) {
            self.hold_minutes = 5;
        }
        if !matches!(self.banner_minutes, 0 | 1 | 3 | 5) {
            self.banner_minutes = 1;
        }
        self.custom_meeting_domain = self
            .custom_meeting_domain
            .replace(['\r', '\n', '\t'], "")
            .trim()
            .chars()
            .take(200)
            .collect();
        self.hidden_calendars = normalize_name_list(self.hidden_calendars);
        self.no_countdown_calendars = normalize_name_list(self.no_countdown_calendars);
        self
    }
}

pub(crate) fn normalize_remind_minutes(minutes: u32) -> u32 {
    if matches!(minutes, 0 | 5 | 10 | 15 | 30 | 60) {
        minutes
    } else {
        10
    }
}

fn normalize_name_list(values: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in values {
        let trimmed: String = item.trim().chars().take(120).collect();
        if trimmed.is_empty() || !seen.insert(trimmed.clone()) {
            continue;
        }
        out.push(trimmed);
        if out.len() >= MAX_LIST_ENTRIES {
            break;
        }
    }
    out
}

fn valid_domain_host(candidate: &str) -> bool {
    let (host, port) = match candidate.split_once(':') {
        Some((host, port)) if !port.contains(':') => (host, Some(port)),
        Some(_) => return false,
        None => (candidate, None),
    };
    if let Some(port) = port {
        if port.is_empty() || port.len() > 5 || !port.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        let Ok(number) = port.parse::<u32>() else { return false };
        if !(1..=65535).contains(&number) {
            return false;
        }
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let Some((tld, rest)) = labels.split_last() else { return false };
    if !(2..=63).contains(&tld.len()) || !tld.bytes().all(|b| b.is_ascii_lowercase()) {
        return false;
    }
    rest.iter().all(|label| {
        let bytes = label.as_bytes();
        let len = bytes.len();
        (1..=63).contains(&len)
            && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
            && (bytes[len - 1].is_ascii_lowercase() || bytes[len - 1].is_ascii_digit())
            && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
    })
}

pub(crate) fn parse_meeting_domain(value: &str) -> Option<String> {
    let mut candidate = value.trim().to_ascii_lowercase();
    if candidate.is_empty() || candidate.chars().any(char::is_whitespace) {
        return None;
    }
    if let Some(rest) = candidate.strip_prefix("https://") {
        candidate = rest.to_owned();
    } else if let Some(rest) = candidate.strip_prefix("http://") {
        candidate = rest.to_owned();
    } else if candidate.contains("://") {
        return None;
    }
    if let Some(slash) = candidate.find(['/', '?', '#']) {
        candidate.truncate(slash);
    }
    valid_domain_host(&candidate).then_some(candidate)
}

fn is_url_stop(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '<' | '>' | '"' | '\'' | ')' | ']' | '}' | '，' | '。' | '；' | '！' | '）' | '】')
}

fn trim_trailing_punct(raw: &str) -> &str {
    raw.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '\'', '"', ']', '}'])
}

pub(crate) fn extract_custom_meeting_link(text: &str, custom_domain: &str) -> Option<String> {
    let domain = parse_meeting_domain(custom_domain)?;
    if text.is_empty() {
        return None;
    }
    let domain_has_port = domain.contains(':');
    let lower = text.to_ascii_lowercase();
    let mut offset = 0;
    while let Some(pos) = lower[offset..].find("https://") {
        let start = offset + pos;
        let rest = &text[start..];
        let end = rest.find(is_url_stop).unwrap_or(rest.len());
        let cleaned = trim_trailing_punct(&rest[..end]);
        offset = start + end.max(8);
        let Ok(parsed) = reqwest::Url::parse(cleaned) else { continue };
        if parsed.scheme() != "https" {
            continue;
        }
        let Some(hostname) = parsed.host_str().map(str::to_ascii_lowercase) else { continue };
        let host = match parsed.port() {
            Some(port) => format!("{hostname}:{port}"),
            None => hostname.clone(),
        };
        let matched = if domain_has_port {
            host == domain
        } else {
            hostname == domain || hostname.ends_with(&format!(".{domain}"))
        };
        if matched {
            return Some(parsed.as_str().to_owned());
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreparedEvent {
    pub(crate) event: CalendarEvent,
    pub(crate) calendars: Vec<String>,
}

impl PreparedEvent {
    pub(crate) fn from_event(event: CalendarEvent) -> Self {
        let calendars = collect_calendars(std::iter::once(event.calendar.as_str()));
        Self { event, calendars }
    }

    pub(crate) fn with_custom_domain(mut self, custom_domain: &str) -> Self {
        if self.event.meeting_link.is_none() && !custom_domain.is_empty() {
            if let Some(location) = self.event.location.as_deref() {
                if let Some(link) = extract_custom_meeting_link(location, custom_domain) {
                    self.event.meeting_link = Some(link);
                }
            }
        }
        self
    }

    pub(crate) fn sources(&self) -> Vec<String> {
        if !self.calendars.is_empty() {
            collect_calendars(self.calendars.iter().map(String::as_str))
        } else {
            collect_calendars(std::iter::once(self.event.calendar.as_str()))
        }
    }
}

fn collect_calendars<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for name in names {
        let trimmed = name.trim();
        if trimmed.is_empty() || !seen.insert(trimmed.to_owned()) {
            continue;
        }
        out.push(trimmed.to_owned());
    }
    out
}

fn normalize_key_text(value: Option<&str>) -> String {
    let Some(raw) = value else { return String::new() };
    raw.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn is_todo_event(uid: &str) -> bool {
    uid.starts_with(TIMED_TODO_UID) || uid.starts_with(SCHEDULED_TODO_UID)
}

fn duplicate_event_key(event: &CalendarEvent) -> Option<String> {
    if is_todo_event(&event.uid) {
        return None;
    }
    let title = normalize_key_text(Some(&event.title));
    if title.is_empty() {
        return None;
    }
    Some(format!("{title}\0{}\0{}\0{}", event.start_ms, event.end_ms, u8::from(event.all_day)))
}

fn find_matching_index(out: &[PreparedEvent], bucket: &[usize], incoming_location: &str) -> Option<usize> {
    for &index in bucket {
        if normalize_key_text(out[index].event.location.as_deref()) == incoming_location {
            return Some(index);
        }
    }
    if incoming_location.is_empty() {
        return bucket.first().copied();
    }
    for &index in bucket {
        if normalize_key_text(out[index].event.location.as_deref()).is_empty() {
            return Some(index);
        }
    }
    None
}

fn combine_events(existing: &PreparedEvent, incoming: PreparedEvent) -> PreparedEvent {
    let existing_sources = existing.sources();
    let incoming_sources = incoming.sources();
    let sources = collect_calendars(existing_sources.iter().chain(incoming_sources.iter()).map(String::as_str));
    let existing_location = existing.event.location.as_ref().filter(|loc| !loc.trim().is_empty()).cloned();
    let incoming_location = incoming.event.location.filter(|loc| !loc.trim().is_empty());
    let meeting_link = existing
        .event
        .meeting_link
        .as_ref()
        .filter(|link| !link.is_empty())
        .cloned()
        .or_else(|| incoming.event.meeting_link.filter(|link| !link.is_empty()));
    let calendar = sources.first().cloned().unwrap_or_else(|| existing.event.calendar.clone());
    let merged = CalendarEvent {
        uid: existing.event.uid.clone(),
        title: existing.event.title.clone(),
        start_ms: existing.event.start_ms,
        end_ms: existing.event.end_ms,
        all_day: existing.event.all_day,
        location: existing_location.or(incoming_location),
        meeting_link,
        calendar,
        declined: existing.event.declined && incoming.event.declined,
        free: existing.event.free && incoming.event.free,
    };
    PreparedEvent { event: merged, calendars: sources }
}

pub(crate) fn merge_duplicate_events(events: Vec<PreparedEvent>) -> Vec<PreparedEvent> {
    let mut out: Vec<PreparedEvent> = Vec::new();
    let mut buckets: HashMap<String, Vec<usize>> = HashMap::new();
    for item in events {
        let Some(key) = duplicate_event_key(&item.event) else {
            out.push(item);
            continue;
        };
        let incoming_location = normalize_key_text(item.event.location.as_deref());
        if let Some(bucket) = buckets.get_mut(&key) {
            if let Some(index) = find_matching_index(&out, bucket, &incoming_location) {
                out[index] = combine_events(&out[index], item);
                continue;
            }
            bucket.push(out.len());
            out.push(item);
        } else {
            buckets.insert(key, vec![out.len()]);
            out.push(item);
        }
    }
    out
}

pub(crate) fn prepare_events(events: Vec<CalendarEvent>, prefs: &CalendarPrefs) -> Vec<PreparedEvent> {
    let hidden: HashSet<&str> = prefs.hidden_calendars.iter().map(|name| name.trim()).filter(|name| !name.is_empty()).collect();
    let mut out = Vec::new();
    for event in events {
        if prefs.hide_declined && event.declined {
            continue;
        }
        let mut prepared = PreparedEvent::from_event(event);
        if !hidden.is_empty() {
            let sources = prepared.sources();
            if !sources.is_empty() {
                let visible: Vec<String> = sources.into_iter().filter(|name| !hidden.contains(name.as_str())).collect();
                if visible.is_empty() {
                    continue;
                }
                prepared.event.calendar = visible[0].clone();
                prepared.calendars = visible;
            }
        }
        out.push(prepared.with_custom_domain(&prefs.custom_meeting_domain));
    }
    if prefs.merge_duplicate_events {
        merge_duplicate_events(out)
    } else {
        out
    }
}

pub(crate) struct TodoInput<'a> {
    pub(crate) id: &'a str,
    pub(crate) title: &'a str,
    pub(crate) completed: bool,
}

fn parse_clock_hm(input: &str) -> Option<(u32, u32, &str)> {
    let bytes = input.as_bytes();
    let mut idx = 0;
    while idx < bytes.len() && idx < 2 && bytes[idx].is_ascii_digit() {
        idx += 1;
    }
    if idx == 0 {
        return None;
    }
    let hours = input[..idx].parse::<u32>().ok()?;
    let after_hour = &input[idx..];
    let after_colon = after_hour.strip_prefix(':').or_else(|| after_hour.strip_prefix('：'))?;
    let m_bytes = after_colon.as_bytes();
    if m_bytes.len() < 2 || !m_bytes[0].is_ascii_digit() || !m_bytes[1].is_ascii_digit() {
        return None;
    }
    let minutes = after_colon[..2].parse::<u32>().ok()?;
    Some((hours, minutes, &after_colon[2..]))
}

fn local_day_time_ms(day_ms: i64, hour: u32, minute: u32) -> Option<i64> {
    let local = Local.timestamp_millis_opt(day_ms).single()?;
    let naive = local.date_naive().and_hms_opt(hour, minute, 0)?;
    let dt = Local.from_local_datetime(&naive).earliest()?;
    Some(dt.timestamp_millis())
}

fn extract_https_and_strip(text: &str) -> (String, Option<String>) {
    let mut link = None;
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    while let Some(pos) = text[cursor..].find("https://") {
        let start = cursor + pos;
        out.push_str(&text[cursor..start]);
        let rest = &text[start..];
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let token = &rest[..end];
        if link.is_none() && token.len() > "https://".len() {
            link = Some(token.to_owned());
        }
        cursor = start + end;
    }
    out.push_str(&text[cursor..]);
    let cleaned = out.trim().to_owned();
    let title = if cleaned.is_empty() { text.trim().to_owned() } else { cleaned };
    (title, link)
}

fn timed_todo_event(uid: String, text: &str, day_ms: i64, calendar_name: &str) -> Option<CalendarEvent> {
    let trimmed_start = text.trim_start();
    let (h1, m1, mut rest) = parse_clock_hm(trimmed_start)?;
    if h1 > 23 || m1 > 59 {
        return None;
    }
    let mut end_hm = None;
    let after_ws = rest.trim_start();
    if let Some(after_sep) = after_ws
        .strip_prefix('-')
        .or_else(|| after_ws.strip_prefix('~'))
        .or_else(|| after_ws.strip_prefix('～'))
        .or_else(|| after_ws.strip_prefix('–'))
        .or_else(|| after_ws.strip_prefix('—'))
    {
        if let Some((h2, m2, after_end)) = parse_clock_hm(after_sep.trim_start()) {
            end_hm = Some((h2, m2));
            rest = after_end;
        }
    }
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let body = rest.trim_start();
    if body.is_empty() {
        return None;
    }
    let start_ms = local_day_time_ms(day_ms, h1, m1)?;
    let mut end_ms = start_ms + DEFAULT_TODO_LENGTH_MS;
    if let Some((h2, m2)) = end_hm {
        if h2 <= 23 && m2 <= 59 {
            if let Some(candidate) = local_day_time_ms(day_ms, h2, m2) {
                if candidate > start_ms {
                    end_ms = candidate;
                }
            }
        }
    }
    let (title, meeting_link) = extract_https_and_strip(body);
    Some(CalendarEvent {
        uid,
        title,
        start_ms,
        end_ms,
        all_day: false,
        location: None,
        meeting_link,
        calendar: calendar_name.to_owned(),
        declined: false,
        free: false,
    })
}

pub(crate) fn todo_events(todos: &[TodoInput<'_>], now_ms: i64, calendar_name: &str) -> Vec<CalendarEvent> {
    todos
        .iter()
        .filter(|todo| !todo.completed)
        .filter_map(|todo| timed_todo_event(format!("{TIMED_TODO_UID}{}", todo.id), todo.title, now_ms, calendar_name))
        .collect()
}
