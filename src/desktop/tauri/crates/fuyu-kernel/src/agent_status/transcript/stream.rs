use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, Read},
    sync::{Mutex, PoisonError},
    thread,
    time::Instant,
};

use serde::Serialize;
use serde_json::Value;

use super::{redact_secrets, watch};

pub(super) const HOST_STREAM_EVENT: &str = "agents.transcript.stream";
const THROTTLE_MS: u64 = 100;
const MAX_PACKET_BYTES: usize = 4096;
const MAX_FIELD_BYTES: usize = 512 * 1024;
const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptStreamEvent {
    pub provider: String,
    pub session_id: String,
    pub stream_id: String,
    pub phase: String,
    pub seq: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Need {
    Nothing,
    Replace,
    ReplaceEvenEmpty,
}

struct Field {
    raw: String,
    settled_raw: usize,
    settled: String,
    sent: String,
    need: Need,
}

impl Field {
    fn new() -> Self {
        Self {
            raw: String::new(),
            settled_raw: 0,
            settled: String::new(),
            sent: String::new(),
            need: Need::Nothing,
        }
    }

    fn is_empty_raw(&self) -> bool {
        self.raw.is_empty()
    }

    fn push(&mut self, piece: &str) {
        if self.raw.len() + piece.len() <= MAX_FIELD_BYTES {
            self.raw.push_str(piece);
        }
    }

    fn reset(&mut self) {
        let stale = !self.sent.is_empty() || self.need == Need::ReplaceEvenEmpty;
        *self = Self::new();
        if stale {
            self.need = Need::ReplaceEvenEmpty;
        }
    }

    fn resync(&mut self) {
        self.sent.clear();
        if self.need == Need::Nothing {
            self.need = Need::Replace;
        }
    }

    fn redacted(&mut self) -> String {
        if let Some(newline) = self.raw[self.settled_raw..].rfind('\n') {
            let end = self.settled_raw + newline + 1;
            self.settled.push_str(&redact_secrets(&self.raw[self.settled_raw..end]));
            self.settled_raw = end;
        }
        let mut full = self.settled.clone();
        full.push_str(&redact_secrets(&self.raw[self.settled_raw..]));
        full
    }

    fn take(&mut self) -> Vec<(String, bool)> {
        let now = self.redacted();
        let forced = self.need;
        self.need = Need::Nothing;
        let replace = match forced {
            Need::ReplaceEvenEmpty => true,
            Need::Replace => !now.is_empty(),
            Need::Nothing => !now.starts_with(&self.sent),
        };
        if replace {
            self.sent = now.clone();
            return split_packets(&now, true);
        }
        if now.len() == self.sent.len() {
            return Vec::new();
        }
        let suffix = now[self.sent.len()..].to_string();
        self.sent = now;
        split_packets(&suffix, false)
    }
}

fn split_packets(text: &str, replace: bool) -> Vec<(String, bool)> {
    if text.is_empty() {
        return vec![(String::new(), replace)];
    }
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut end = rest.len().min(MAX_PACKET_BYTES);
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        out.push((rest[..end].to_string(), replace && out.is_empty()));
        rest = &rest[end..];
    }
    out
}

pub struct StreamRelay {
    provider: String,
    session_id: String,
    stream_id: String,
    seq: u64,
    message_id: Option<String>,
    text: Field,
    thinking: Field,
    last_flush_ms: Option<u64>,
    pending: bool,
    epoch: Option<u64>,
    emitted: bool,
    finished: bool,
}

impl StreamRelay {
    pub fn new(provider: &str, session_id: &str, stream_id: String) -> Self {
        Self {
            provider: provider.to_string(),
            session_id: session_id.to_string(),
            stream_id,
            seq: 0,
            message_id: None,
            text: Field::new(),
            thinking: Field::new(),
            last_flush_ms: None,
            pending: false,
            epoch: None,
            emitted: false,
            finished: false,
        }
    }

    pub fn feed_line(&mut self, line: &str, now_ms: u64, subscription: Option<u64>) -> Vec<TranscriptStreamEvent> {
        if self.finished {
            return Vec::new();
        }
        let Ok(value) = serde_json::from_str::<Value>(line.trim()) else {
            return Vec::new();
        };
        match value["type"].as_str() {
            Some("stream_event") => {
                if !value["parent_tool_use_id"].is_null() {
                    return Vec::new();
                }
                self.on_event(&value["event"], now_ms, subscription)
            }
            Some("result") => {
                let failed = value["is_error"].as_bool().unwrap_or(false);
                let mut out = self.flush(now_ms, subscription);
                out.extend(self.finish(if failed { "abort" } else { "done" }, subscription));
                out
            }
            _ => self.flush(now_ms, subscription),
        }
    }

    pub fn finish_eof(&mut self, now_ms: u64, subscription: Option<u64>) -> Vec<TranscriptStreamEvent> {
        if self.finished {
            return Vec::new();
        }
        let mut out = self.flush(now_ms, subscription);
        out.extend(self.finish("abort", subscription));
        out
    }

    pub(super) fn is_finished(&self) -> bool {
        self.finished
    }

    pub(super) fn push_assistant_blocks(
        &mut self,
        message_id: &str,
        thinking: Option<&str>,
        text: Option<&str>,
        now_ms: u64,
        subscription: Option<u64>,
    ) -> Vec<TranscriptStreamEvent> {
        if self.finished {
            return Vec::new();
        }
        if self.message_id.as_deref() != Some(message_id) {
            self.message_id = Some(message_id.to_string());
            self.text.reset();
            self.thinking.reset();
        }
        if let Some(piece) = thinking.filter(|value| !value.is_empty()) {
            if !self.thinking.is_empty_raw() {
                self.thinking.push("\n");
            }
            self.thinking.push(piece);
            self.pending = true;
        }
        if let Some(piece) = text.filter(|value| !value.is_empty()) {
            if !self.text.is_empty_raw() {
                self.text.push("\n");
            }
            self.text.push(piece);
            self.pending = true;
        }
        self.flush(now_ms, subscription)
    }

    pub(super) fn finish_turn(
        &mut self,
        abort: bool,
        now_ms: u64,
        subscription: Option<u64>,
    ) -> Vec<TranscriptStreamEvent> {
        if self.finished {
            return Vec::new();
        }
        let mut out = self.flush(now_ms, subscription);
        out.extend(self.finish(if abort { "abort" } else { "done" }, subscription));
        out
    }

    fn on_event(&mut self, event: &Value, now_ms: u64, subscription: Option<u64>) -> Vec<TranscriptStreamEvent> {
        match event["type"].as_str() {
            Some("message_start") => {
                self.message_id = event["message"]["id"].as_str().filter(|id| !id.is_empty()).map(str::to_string);
                self.text.reset();
                self.thinking.reset();
                self.pending = true;
                Vec::new()
            }
            Some("content_block_delta") => {
                let delta = &event["delta"];
                match delta["type"].as_str() {
                    Some("text_delta") => self.text.push(delta["text"].as_str().unwrap_or_default()),
                    Some("thinking_delta") => self.thinking.push(delta["thinking"].as_str().unwrap_or_default()),
                    _ => return Vec::new(),
                }
                self.pending = true;
                let due = self.last_flush_ms.is_none_or(|last| now_ms.saturating_sub(last) >= THROTTLE_MS);
                if due {
                    self.flush(now_ms, subscription)
                } else {
                    Vec::new()
                }
            }
            _ => self.flush(now_ms, subscription),
        }
    }

    fn flush(&mut self, now_ms: u64, subscription: Option<u64>) -> Vec<TranscriptStreamEvent> {
        if !self.pending {
            return Vec::new();
        }
        self.pending = false;
        self.last_flush_ms = Some(now_ms);
        let Some(epoch) = subscription else {
            self.epoch = None;
            return Vec::new();
        };
        if self.epoch != Some(epoch) {
            self.epoch = Some(epoch);
            self.text.resync();
            self.thinking.resync();
        }
        let mut out = Vec::new();
        for (is_text, packets) in [(true, self.text.take()), (false, self.thinking.take())] {
            for (piece, replace) in packets {
                self.seq += 1;
                self.emitted = true;
                out.push(TranscriptStreamEvent {
                    provider: self.provider.clone(),
                    session_id: self.session_id.clone(),
                    stream_id: self.stream_id.clone(),
                    phase: "delta".to_string(),
                    seq: self.seq,
                    message_id: self.message_id.clone(),
                    role: Some("assistant".to_string()),
                    text: is_text.then(|| piece.clone()),
                    thinking: (!is_text).then_some(piece),
                    mode: Some(if replace { "replace" } else { "append" }.to_string()),
                });
            }
        }
        out
    }

    fn finish(&mut self, phase: &str, subscription: Option<u64>) -> Vec<TranscriptStreamEvent> {
        self.finished = true;
        if !self.emitted || subscription.is_none() {
            return Vec::new();
        }
        self.seq += 1;
        vec![TranscriptStreamEvent {
            provider: self.provider.clone(),
            session_id: self.session_id.clone(),
            stream_id: self.stream_id.clone(),
            phase: phase.to_string(),
            seq: self.seq,
            message_id: self.message_id.clone(),
            role: None,
            text: None,
            thinking: None,
            mode: None,
        }]
    }
}

fn read_capped_line<R: BufRead>(reader: &mut R, line: &mut Vec<u8>) -> io::Result<bool> {
    line.clear();
    let mut overflow = false;
    let mut read_any = false;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(read_any);
        }
        read_any = true;
        let newline = available.iter().position(|byte| *byte == b'\n');
        let take = newline.unwrap_or(available.len());
        if !overflow {
            line.extend_from_slice(&available[..take]);
            if line.len() > MAX_LINE_BYTES {
                overflow = true;
                line.clear();
            }
        }
        reader.consume(take + usize::from(newline.is_some()));
        if newline.is_some() {
            return Ok(true);
        }
    }
}

pub fn extract_stream_session_id(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if !trimmed.starts_with('{') {
        return None;
    }
    let parsed: Value = serde_json::from_str(trimmed).ok()?;
    let id = parsed.get("session_id").and_then(Value::as_str)?.trim();
    if id.is_empty() || !super::valid_session_id(id) {
        return None;
    }
    Some(id.to_owned())
}

#[cfg(test)]
pub fn run_relay<R: Read>(
    reader: R,
    relay: StreamRelay,
    subscription: impl Fn() -> Option<u64>,
    emit: impl FnMut(TranscriptStreamEvent),
) {
    run_relay_with_session_observer(reader, relay, subscription, emit, |_| {});
}

pub fn run_relay_with_session_observer<R: Read>(
    reader: R,
    mut relay: StreamRelay,
    subscription: impl Fn() -> Option<u64>,
    mut emit: impl FnMut(TranscriptStreamEvent),
    mut on_session_id: impl FnMut(&str),
) {
    let started = Instant::now();
    let now = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut reader = BufReader::with_capacity(64 * 1024, reader);
    let mut line = Vec::new();
    while let Ok(true) = read_capped_line(&mut reader, &mut line) {
        if line.is_empty() {
            continue;
        }
        let text = String::from_utf8_lossy(&line);
        if let Some(observed) = extract_stream_session_id(&text) {
            on_session_id(&observed);
        }
        for event in relay.feed_line(&text, now(), subscription()) {
            emit(event);
        }
    }
    for event in relay.finish_eof(now(), subscription()) {
        emit(event);
    }
}

type PipeKey = (String, String);

static ACTIVE_PIPE_STREAMS: Mutex<Option<HashMap<PipeKey, usize>>> = Mutex::new(None);

struct PipeStreamGuard {
    key: PipeKey,
}

impl PipeStreamGuard {
    fn enter(provider: &str, session_id: &str) -> Self {
        let key = (provider.to_string(), session_id.to_string());
        let mut guard = ACTIVE_PIPE_STREAMS.lock().unwrap_or_else(PoisonError::into_inner);
        *guard.get_or_insert_with(HashMap::new).entry(key.clone()).or_insert(0) += 1;
        Self { key }
    }
}

impl Drop for PipeStreamGuard {
    fn drop(&mut self) {
        let mut guard = ACTIVE_PIPE_STREAMS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(map) = guard.as_mut() {
            if let Some(count) = map.get_mut(&self.key) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    map.remove(&self.key);
                }
            }
        }
    }
}

pub(super) fn has_active_pipe_stream(provider: &str, session_id: &str) -> bool {
    let guard = ACTIVE_PIPE_STREAMS.lock().unwrap_or_else(PoisonError::into_inner);
    guard
        .as_ref()
        .is_some_and(|map| map.get(&(provider.to_string(), session_id.to_string())).copied().unwrap_or(0) > 0)
}

#[cfg(test)]
pub(super) fn enter_pipe_stream_for_test(provider: &str, session_id: &str) -> impl Drop {
    PipeStreamGuard::enter(provider, session_id)
}

pub fn start_relay<R: Read + Send + 'static>(provider: &str, session_id: &str, reader: R) {
    start_relay_with_session_observer(provider, session_id, reader, |_| {});
}

pub fn start_relay_with_session_observer<R: Read + Send + 'static>(
    provider: &str,
    session_id: &str,
    reader: R,
    on_session_id: impl FnMut(&str) + Send + 'static,
) {
    let stream_id = format!(
        "{session_id}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis())
            .unwrap_or(0)
    );
    let relay = StreamRelay::new(provider, session_id, stream_id);
    let provider = provider.to_string();
    let session_id = session_id.to_string();
    let _ = thread::Builder::new().name("fuyu-claude-stream".to_string()).spawn(move || {
        let _active = PipeStreamGuard::enter(&provider, &session_id);
        let key = (provider, session_id);
        run_relay_with_session_observer(
            reader,
            relay,
            || watch::subscription_epoch(&key.0, &key.1),
            |event| {
                if let Ok(value) = serde_json::to_value(event) {
                    crate::agent_status::env::emit_to_plugin_host(HOST_STREAM_EVENT, value);
                }
            },
            on_session_id,
        );
    });
}
