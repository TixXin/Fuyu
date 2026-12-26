mod claude;
mod codex;
mod text;
pub(crate) mod time;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use self::{claude::ClaudeState, codex::CodexState, text::append_bounded};

const DEFAULT_MAX_LINE_BYTES: usize = 2 * 1024 * 1024;
const DEFAULT_MAX_TEXT_BYTES: usize = 16 * 1024;
const DEFAULT_MAX_TURNS: usize = 200;
const DEFAULT_MAX_FILES: usize = 500;
const LINE_SHRINK_THRESHOLD: usize = 64 * 1024;
const MAX_PATH_BYTES: usize = 4 * 1024;
const MAX_PENDING_EDITS: usize = 64;

/// Which agent wrote the JSONL session record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    /// Claude Code session JSONL.
    Claude,
    /// Codex session JSONL.
    Codex,
}

/// Memory bounds enforced while reading a session record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Limits {
    /// Maximum bytes buffered for one JSONL line; longer lines are skipped. Defaults to 2 MiB.
    pub max_line_bytes: usize,
    /// Maximum UTF-8 bytes kept per prompt or reply body; longer text is cut and flagged. Defaults to 16 KiB.
    pub max_text_bytes: usize,
    /// Maximum number of most recent turns kept; older turns are dropped. Defaults to 200.
    pub max_turns: usize,
    /// Maximum number of distinct modified file paths tracked. Defaults to 500.
    pub max_files: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_line_bytes: DEFAULT_MAX_LINE_BYTES,
            max_text_bytes: DEFAULT_MAX_TEXT_BYTES,
            max_turns: DEFAULT_MAX_TURNS,
            max_files: DEFAULT_MAX_FILES,
        }
    }
}

/// Cleaned text of a prompt or reply, with a flag when it was cut to fit [`Limits::max_text_bytes`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Body {
    /// Cleaned UTF-8 text, truncated on a character boundary when longer than the limit.
    pub text: String,
    /// `true` when additional text was cut off to stay within [`Limits::max_text_bytes`].
    pub truncated: bool,
}

/// One user-prompt and assistant-reply turn in a session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Turn {
    /// 1-based turn index in the session; keeps incrementing even when older turns are dropped.
    pub index: u32,
    /// User prompt that started this turn (empty if the stream started mid-turn).
    pub prompt: Body,
    /// Assistant reply body accumulated across this turn.
    pub reply: Body,
    /// Unix epoch milliseconds when the turn started, when present in the record.
    pub started_ms: Option<u64>,
    /// Unix epoch milliseconds of the latest activity in the turn, when present in the record.
    pub ended_ms: Option<u64>,
    /// Elapsed milliseconds for the turn, when timestamps or an explicit turn duration are available.
    pub duration_ms: Option<u64>,
}

/// One file modified during the session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FileEdit {
    /// File path as recorded by the agent.
    pub path: String,
    /// Number of modification operations recorded for this file.
    pub edits: u32,
}

/// Extracted turns, durations, and modified files of a session record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Summary {
    /// Most recent turns in chronological order (at most [`Limits::max_turns`]).
    pub turns: Vec<Turn>,
    /// Number of earlier turns dropped to stay within [`Limits::max_turns`].
    pub dropped_turns: u32,
    /// Distinct modified files in order of first edit (at most [`Limits::max_files`]).
    pub files: Vec<FileEdit>,
    /// `true` when more distinct file paths were seen after reaching [`Limits::max_files`].
    pub files_truncated: bool,
    /// Number of bad, invalid UTF-8, oversized, or truncated lines skipped.
    pub skipped_lines: u32,
}

enum Parser {
    Claude(ClaudeState),
    Codex(CodexState),
}

pub(crate) struct SessionAcc {
    limits: Limits,
    turns: VecDeque<Turn>,
    total_turns: u32,
    dropped_turns: u32,
    active_turn: bool,
    files: Vec<FileEdit>,
    file_index: HashMap<String, usize>,
    files_truncated: bool,
    pending_edits: VecDeque<(String, Vec<String>)>,
    skipped_lines: u32,
}

impl SessionAcc {
    fn new(limits: Limits) -> Self {
        Self {
            limits,
            turns: VecDeque::new(),
            total_turns: 0,
            dropped_turns: 0,
            active_turn: false,
            files: Vec::new(),
            file_index: HashMap::new(),
            files_truncated: false,
            pending_edits: VecDeque::new(),
            skipped_lines: 0,
        }
    }

    pub(crate) fn start_turn(&mut self, prompt: &str, started_ms: Option<u64>) {
        self.total_turns = self.total_turns.saturating_add(1);
        if self.limits.max_turns == 0 {
            self.dropped_turns = self.dropped_turns.saturating_add(1);
            self.active_turn = true;
            return;
        }
        if self.turns.len() >= self.limits.max_turns {
            self.turns.pop_front();
            self.dropped_turns = self.dropped_turns.saturating_add(1);
        }
        let mut body = Body::default();
        append_bounded(&mut body, prompt, self.limits.max_text_bytes);
        self.turns.push_back(Turn {
            index: self.total_turns,
            prompt: body,
            reply: Body::default(),
            started_ms,
            ended_ms: None,
            duration_ms: None,
        });
        self.active_turn = true;
    }

    pub(crate) fn append_reply(&mut self, reply: &str, ts: Option<u64>) {
        if !self.active_turn {
            self.start_turn("", ts);
        } else {
            self.touch_turn(ts);
        }
        if let Some(turn) = self.turns.back_mut() {
            append_bounded(&mut turn.reply, reply, self.limits.max_text_bytes);
        }
    }

    pub(crate) fn current_reply_empty(&self) -> bool {
        if self.limits.max_turns == 0 {
            return false;
        }
        !self.active_turn || self.turns.back().is_none_or(|turn| turn.reply.text.is_empty() && !turn.reply.truncated)
    }

    pub(crate) fn touch_turn(&mut self, ts: Option<u64>) {
        if !self.active_turn {
            return;
        }
        let (Some(ts), Some(turn)) = (ts, self.turns.back_mut()) else {
            return;
        };
        turn.ended_ms = Some(turn.ended_ms.map_or(ts, |prev| prev.max(ts)));
        turn.duration_ms = turn.started_ms.and_then(|start| turn.ended_ms?.checked_sub(start));
    }

    pub(crate) fn close_turn(&mut self, ts: Option<u64>) {
        self.touch_turn(ts);
        self.active_turn = false;
    }

    pub(crate) fn set_fallback_duration(&mut self, duration_ms: u64) {
        if let Some(turn) = self.turns.back_mut()
            && turn.duration_ms.is_none()
        {
            turn.duration_ms = Some(duration_ms);
        }
    }

    pub(crate) fn record_file_edits(&mut self, call_id: Option<&str>, paths: &[String]) {
        let mut recorded: Vec<String> = Vec::new();
        for raw in paths {
            let path = raw.trim();
            if path.is_empty() || path.len() > MAX_PATH_BYTES {
                continue;
            }
            if let Some(&idx) = self.file_index.get(path) {
                self.files[idx].edits = self.files[idx].edits.saturating_add(1);
                recorded.push(path.to_owned());
            } else if self.files.len() < self.limits.max_files {
                let idx = self.files.len();
                self.files.push(FileEdit {
                    path: path.to_owned(),
                    edits: 1,
                });
                self.file_index.insert(path.to_owned(), idx);
                recorded.push(path.to_owned());
            } else {
                self.files_truncated = true;
            }
        }
        if let Some(id) = call_id
            && !recorded.is_empty()
        {
            if self.pending_edits.len() >= MAX_PENDING_EDITS {
                self.pending_edits.pop_front();
            }
            self.pending_edits.push_back((id.to_owned(), recorded));
        }
    }

    pub(crate) fn revert_call_edits(&mut self, call_id: &str) {
        let Some(pos) = self.pending_edits.iter().position(|(id, _)| id == call_id) else {
            return;
        };
        let Some((_, paths)) = self.pending_edits.remove(pos) else {
            return;
        };
        for path in paths {
            if let Some(&idx) = self.file_index.get(&path) {
                let edits = &mut self.files[idx].edits;
                *edits = edits.saturating_sub(1);
                if *edits == 0 {
                    self.files.remove(idx);
                    self.file_index.remove(&path);
                    for entry in self.file_index.values_mut() {
                        if *entry > idx {
                            *entry -= 1;
                        }
                    }
                }
            }
        }
    }

    fn summary(&self) -> Summary {
        Summary {
            turns: self.turns.iter().cloned().collect(),
            dropped_turns: self.dropped_turns,
            files: self.files.clone(),
            files_truncated: self.files_truncated,
            skipped_lines: self.skipped_lines,
        }
    }
}

/// Streaming, bounded-memory parser for Claude Code and Codex JSONL session records.
///
/// Feed raw bytes in arbitrary chunks with [`Reader::feed`] (chunks may split lines or multi-byte
/// UTF-8 sequences anywhere) or feed complete lines with [`Reader::feed_line`]. Call
/// [`Reader::snapshot`] to inspect progress mid-stream, or [`Reader::finish`] at end-of-file to
/// process any trailing line without a newline and retrieve the [`Summary`].
pub struct Reader {
    format: Format,
    parser: Parser,
    acc: SessionAcc,
    line: Vec<u8>,
    skipping_line: bool,
    first_line: bool,
    bytes_read: u64,
}

impl Reader {
    /// Creates a reader for `format` using [`Limits::default`].
    pub fn new(format: Format) -> Self {
        Self::with_limits(format, Limits::default())
    }

    /// Creates a reader for `format` with custom memory bounds.
    pub fn with_limits(format: Format, limits: Limits) -> Self {
        let parser = match format {
            Format::Claude => Parser::Claude(ClaudeState),
            Format::Codex => Parser::Codex(CodexState::default()),
        };
        Self {
            format,
            parser,
            acc: SessionAcc::new(limits),
            line: Vec::new(),
            skipping_line: false,
            first_line: true,
            bytes_read: 0,
        }
    }

    /// Which agent format this reader parses.
    pub fn format(&self) -> Format {
        self.format
    }

    /// Memory bounds enforced by this reader.
    pub fn limits(&self) -> Limits {
        self.acc.limits
    }

    /// Total number of raw bytes fed through [`Reader::feed`] so far.
    pub fn read(&self) -> u64 {
        self.bytes_read
    }

    /// Feeds the next chunk of raw bytes from a JSONL record.
    ///
    /// Chunks may be cut anywhere, including mid-line or inside a multi-byte UTF-8 character.
    pub fn feed(&mut self, chunk: &[u8]) {
        self.bytes_read = self.bytes_read.saturating_add(chunk.len() as u64);
        let mut rest = chunk;
        while !rest.is_empty() {
            if self.skipping_line {
                match rest.iter().position(|&byte| byte == b'\n') {
                    Some(nl) => {
                        self.skipping_line = false;
                        self.first_line = false;
                        rest = &rest[nl + 1..];
                    }
                    None => return,
                }
                continue;
            }
            match rest.iter().position(|&byte| byte == b'\n') {
                Some(nl) => {
                    let seg = &rest[..nl];
                    rest = &rest[nl + 1..];
                    if self.line.len().saturating_add(seg.len()) > self.acc.limits.max_line_bytes {
                        self.clear_line_buffer();
                        self.first_line = false;
                        self.acc.skipped_lines = self.acc.skipped_lines.saturating_add(1);
                        continue;
                    }
                    if self.line.is_empty() {
                        self.process_raw_line(seg);
                    } else {
                        self.line.extend_from_slice(seg);
                        let mut owned = std::mem::take(&mut self.line);
                        self.process_raw_line(&owned);
                        owned.clear();
                        if owned.capacity() > LINE_SHRINK_THRESHOLD {
                            owned.shrink_to(LINE_SHRINK_THRESHOLD);
                        }
                        self.line = owned;
                    }
                }
                None => {
                    if self.line.len().saturating_add(rest.len()) > self.acc.limits.max_line_bytes {
                        self.clear_line_buffer();
                        self.skipping_line = true;
                        self.acc.skipped_lines = self.acc.skipped_lines.saturating_add(1);
                    } else {
                        self.line.extend_from_slice(rest);
                    }
                    return;
                }
            }
        }
    }

    /// Feeds one complete UTF-8 line without requiring a trailing newline.
    pub fn feed_line(&mut self, line: &str) {
        if line.len() > self.acc.limits.max_line_bytes {
            self.first_line = false;
            self.acc.skipped_lines = self.acc.skipped_lines.saturating_add(1);
            return;
        }
        let cleaned = line.strip_suffix('\r').unwrap_or(line);
        let cleaned = if self.first_line {
            self.first_line = false;
            cleaned.strip_prefix('\u{feff}').unwrap_or(cleaned)
        } else {
            cleaned
        };
        self.process_str_line(cleaned);
    }

    /// Returns a cloned [`Summary`] of all complete lines processed so far.
    pub fn snapshot(&self) -> Summary {
        self.acc.summary()
    }

    /// Hands over the turns gathered since the last call and forgets them, so that the next reply
    /// starts a turn of its own.
    pub fn take_turns(&mut self) -> Vec<Turn> {
        self.acc.active_turn = false;
        self.acc.turns.drain(..).collect()
    }

    /// Processes any remaining buffered trailing line and returns the [`Summary`].
    pub fn finish(mut self) -> Summary {
        if !self.skipping_line && !self.line.is_empty() {
            let owned = std::mem::take(&mut self.line);
            self.process_raw_line(&owned);
        }
        self.acc.summary()
    }

    fn clear_line_buffer(&mut self) {
        self.line.clear();
        if self.line.capacity() > LINE_SHRINK_THRESHOLD {
            self.line.shrink_to(LINE_SHRINK_THRESHOLD);
        }
    }

    fn process_raw_line(&mut self, raw: &[u8]) {
        let trimmed = raw.strip_suffix(b"\r").unwrap_or(raw);
        let trimmed = if self.first_line {
            self.first_line = false;
            trimmed.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(trimmed)
        } else {
            trimmed
        };
        match std::str::from_utf8(trimmed) {
            Ok(line) => self.process_str_line(line),
            Err(_) => {
                self.acc.skipped_lines = self.acc.skipped_lines.saturating_add(1);
            }
        }
    }

    fn process_str_line(&mut self, line: &str) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        let Ok(record) = serde_json::from_str::<Value>(trimmed) else {
            self.acc.skipped_lines = self.acc.skipped_lines.saturating_add(1);
            return;
        };
        if !record.is_object() {
            self.acc.skipped_lines = self.acc.skipped_lines.saturating_add(1);
            return;
        }
        match &mut self.parser {
            Parser::Claude(state) => state.feed(&record, &mut self.acc),
            Parser::Codex(state) => state.feed(&record, &mut self.acc),
        }
    }
}

/// Parses a complete JSONL byte slice in one call with [`Limits::default`].
pub fn parse(format: Format, bytes: &[u8]) -> Summary {
    let mut reader = Reader::new(format);
    reader.feed(bytes);
    reader.finish()
}
