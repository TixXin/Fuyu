use std::{
    collections::{hash_map::DefaultHasher, HashMap},
    fs::{self, File},
    hash::{Hash, Hasher},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    thread,
    time::SystemTime,
};

use super::{
    locate::{LocatedTranscript, TranscriptFormat},
    parse_text, parsers, read_bounded_file, TranscriptMessage,
};

const CHUNK_BYTES: usize = 256 * 1024;
const CHUNK_MODE_BYTES: u64 = 1024 * 1024;
const MAX_COUNT_WORKERS: usize = 4;
const MAX_CACHED_FILES: usize = 6;
const HEAD_FINGERPRINT_BYTES: u64 = 4096;
const TAIL_FINGERPRINT_BYTES: u64 = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Window {
    Latest,
    After(u64),
    Before(u64),
}

pub(super) struct Page {
    pub(super) messages: Vec<TranscriptMessage>,
    pub(super) has_more: bool,
    pub(super) last_seq: u64,
}

#[derive(Clone)]
struct Chunk {
    start: u64,
    end: u64,
    count: u64,
    open: bool,
    tail: u64,
}

struct FileIndex {
    len: u64,
    modified: Option<SystemTime>,
    head: u64,
    chunks: Vec<Chunk>,
}

static INDEXES: Mutex<Option<HashMap<PathBuf, FileIndex>>> = Mutex::new(None);

fn line_format(format: TranscriptFormat) -> bool {
    !matches!(format, TranscriptFormat::DshCheckpoint)
}

fn fallback_prefix(format: TranscriptFormat) -> &'static str {
    match format {
        TranscriptFormat::ClaudeJsonl => "claude",
        TranscriptFormat::AntigravityJsonl => "ag",
        TranscriptFormat::CodexJsonl => "codex",
        TranscriptFormat::WorkbuddyJsonl => "wb",
        TranscriptFormat::CursorJsonl => "cursor",
        TranscriptFormat::DshCheckpoint => "dsh",
    }
}

pub(super) fn read_page(located: &LocatedTranscript, window: Window, limit: usize) -> Option<Page> {
    let meta = fs::metadata(&located.path).ok().filter(fs::Metadata::is_file)?;
    if meta.len() > CHUNK_MODE_BYTES && line_format(located.format) {
        return chunked_page(located, window, limit);
    }
    let text = read_bounded_file(&located.path)?;
    let messages = parse_text(located.format, &text);
    let last_seq = messages.last().map_or(0, |item| item.seq);
    let (messages, has_more) = slice_window(messages, window, limit);
    Some(Page { messages, has_more, last_seq })
}

fn slice_window(messages: Vec<TranscriptMessage>, window: Window, limit: usize) -> (Vec<TranscriptMessage>, bool) {
    match window {
        Window::Before(before) => {
            let older: Vec<TranscriptMessage> = messages.into_iter().filter(|item| item.seq < before).collect();
            let skip = older.len().saturating_sub(limit);
            (older.into_iter().skip(skip).collect(), skip > 0)
        }
        Window::After(after) => {
            let (taken, _, has_more) = parsers::slice_tail(messages, limit, Some(after));
            (taken, has_more)
        }
        Window::Latest => {
            let (taken, _, has_more) = parsers::slice_tail(messages, limit, None);
            (taken, has_more)
        }
    }
}

pub(super) fn slice_before(messages: Vec<TranscriptMessage>, before: u64, limit: usize) -> (Vec<TranscriptMessage>, bool) {
    slice_window(messages, Window::Before(before), limit)
}

fn chunked_page(located: &LocatedTranscript, window: Window, limit: usize) -> Option<Page> {
    let chunks = refreshed_chunks(&located.path, located.format)?;
    let total: u64 = chunks.iter().map(|chunk| chunk.count).sum();
    let mut bases = Vec::with_capacity(chunks.len());
    let mut running = 0u64;
    for chunk in &chunks {
        bases.push(running);
        running += chunk.count;
    }
    let want = limit.max(1);
    let mut messages: Vec<TranscriptMessage> = Vec::new();
    let has_more = match window {
        Window::Latest | Window::Before(_) => {
            let upto = match window {
                Window::Before(before) => before.saturating_sub(1).min(total),
                _ => total,
            };
            for (chunk, base) in chunks.iter().zip(bases.iter().copied()).rev() {
                if base >= upto || chunk.count == 0 {
                    continue;
                }
                let mut batch = read_chunk(located, chunk, base)?;
                batch.retain(|item| item.seq <= upto);
                batch.append(&mut messages);
                messages = batch;
                if messages.len() >= want {
                    break;
                }
            }
            let skip = messages.len().saturating_sub(want);
            messages.drain(..skip);
            messages.first().is_some_and(|item| item.seq > 1) || (messages.is_empty() && upto > 0)
        }
        Window::After(after) => {
            for (chunk, base) in chunks.iter().zip(bases.iter().copied()) {
                if base + chunk.count <= after {
                    continue;
                }
                let mut batch = read_chunk(located, chunk, base)?;
                batch.retain(|item| item.seq > after);
                messages.append(&mut batch);
                if messages.len() > want {
                    break;
                }
            }
            let more = messages.len() > want;
            messages.truncate(want);
            more
        }
    };
    Some(Page { messages, has_more, last_seq: total })
}

fn read_chunk(located: &LocatedTranscript, chunk: &Chunk, base: u64) -> Option<Vec<TranscriptMessage>> {
    let mut file = File::open(&located.path).ok()?;
    file.seek(SeekFrom::Start(chunk.start)).ok()?;
    let mut bytes = Vec::with_capacity(usize::try_from(chunk.end - chunk.start).unwrap_or(0));
    file.take(chunk.end - chunk.start).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let prefix = fallback_prefix(located.format);
    let mut messages = parse_text(located.format, &text);
    for message in &mut messages {
        let local = message.seq;
        message.seq = base + local;
        if message.id == format!("{prefix}-{local}") {
            message.id = format!("{prefix}-{}", message.seq);
        }
    }
    Some(messages)
}

fn refreshed_chunks(path: &Path, format: TranscriptFormat) -> Option<Vec<Chunk>> {
    let meta = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
    let (len, modified) = (meta.len(), meta.modified().ok());
    let mut stored = {
        let mut guard = INDEXES.lock().unwrap_or_else(PoisonError::into_inner);
        guard.get_or_insert_with(HashMap::new).remove(path)
    };
    if let Some(index) = &stored {
        if index.len == len && index.modified == modified {
            let chunks = index.chunks.clone();
            put_back(path, stored.take());
            return Some(chunks);
        }
    }
    let mut kept: Vec<Chunk> = match stored.take() {
        Some(index) if index.len <= len => reusable(path, index),
        _ => Vec::new(),
    };
    let from = kept.last().map_or(0, |chunk| chunk.end);
    #[cfg(test)]
    SCAN_STARTS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new).insert(path.to_path_buf(), from);
    kept.extend(scan(path, format, from, len)?);
    let chunks = kept.clone();
    let head = head_fingerprint(path, &chunks).unwrap_or_default();
    put_back(path, Some(FileIndex { len, modified, head, chunks: kept }));
    Some(chunks)
}

#[cfg(test)]
static SCAN_STARTS: Mutex<Option<HashMap<PathBuf, u64>>> = Mutex::new(None);

#[cfg(test)]
pub(super) fn last_scan_start_for_test(path: &Path) -> Option<u64> {
    SCAN_STARTS.lock().unwrap_or_else(PoisonError::into_inner).as_ref()?.get(path).copied()
}

fn reusable(path: &Path, index: FileIndex) -> Vec<Chunk> {
    let closed = index.chunks.iter().take_while(|chunk| !chunk.open).count();
    let Ok(mut file) = File::open(path) else { return Vec::new() };
    let Some(first) = index.chunks.first().filter(|_| closed > 0) else { return Vec::new() };
    if fingerprint(&mut file, 0, first.end.min(HEAD_FINGERPRINT_BYTES)) != Some(index.head) {
        return Vec::new();
    }
    let valid = index.chunks[..closed]
        .iter()
        .take_while(|chunk| fingerprint(&mut file, chunk.end.saturating_sub(TAIL_FINGERPRINT_BYTES), chunk.end) == Some(chunk.tail))
        .count();
    let mut chunks = index.chunks;
    chunks.truncate(valid);
    chunks
}

fn fingerprint(file: &mut File, start: u64, end: u64) -> Option<u64> {
    let mut bytes = vec![0u8; usize::try_from(end.checked_sub(start)?).ok()?];
    file.seek(SeekFrom::Start(start)).ok()?;
    file.read_exact(&mut bytes).ok()?;
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    Some(hasher.finish())
}

fn head_fingerprint(path: &Path, chunks: &[Chunk]) -> Option<u64> {
    let first = chunks.first()?;
    fingerprint(&mut File::open(path).ok()?, 0, first.end.min(HEAD_FINGERPRINT_BYTES))
}

fn put_back(path: &Path, index: Option<FileIndex>) {
    let Some(index) = index else { return };
    let mut guard = INDEXES.lock().unwrap_or_else(PoisonError::into_inner);
    let map = guard.get_or_insert_with(HashMap::new);
    if map.len() >= MAX_CACHED_FILES {
        map.clear();
    }
    map.insert(path.to_path_buf(), index);
}

fn scan(path: &Path, format: TranscriptFormat, from: u64, len: u64) -> Option<Vec<Chunk>> {
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut reader = BufReader::with_capacity(64 * 1024, file.take(len.saturating_sub(from)));
    let mut bounds: Vec<(u64, u64, bool)> = Vec::new();
    let mut start = from;
    let mut position = from;
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = reader.read_until(b'\n', &mut line).ok()?;
        if read == 0 {
            break;
        }
        position += read as u64;
        if line.ends_with(b"\n") && position - start >= CHUNK_BYTES as u64 {
            bounds.push((start, position, false));
            start = position;
        }
    }
    if position > start {
        bounds.push((start, position, true));
    }
    count_chunks(path, format, &bounds)
}

fn count_chunks(path: &Path, format: TranscriptFormat, bounds: &[(u64, u64, bool)]) -> Option<Vec<Chunk>> {
    let workers = thread::available_parallelism().map_or(1, usize::from).clamp(1, MAX_COUNT_WORKERS).min(bounds.len().max(1));
    let counted: Vec<Option<Vec<(usize, u64)>>> = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|worker| {
                scope.spawn(move || {
                    let mut counts = Vec::new();
                    for (index, (start, end, _)) in bounds.iter().enumerate().skip(worker).step_by(workers) {
                        counts.push((index, count_range(path, format, *start, *end)?));
                    }
                    Some(counts)
                })
            })
            .collect();
        handles.into_iter().map(|handle| handle.join().ok().flatten()).collect()
    });
    let mut file = File::open(path).ok()?;
    let mut chunks: Vec<Option<Chunk>> = vec![None; bounds.len()];
    for part in counted {
        for (index, count) in part? {
            let (start, end, open) = bounds[index];
            let tail = fingerprint(&mut file, end.saturating_sub(TAIL_FINGERPRINT_BYTES), end).unwrap_or_default();
            chunks[index] = Some(Chunk { start, end, count, open, tail });
        }
    }
    chunks.into_iter().collect()
}

fn count_range(path: &Path, format: TranscriptFormat, start: u64, end: u64) -> Option<u64> {
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::with_capacity(usize::try_from(end - start).unwrap_or(0));
    file.take(end - start).read_to_end(&mut bytes).ok()?;
    Some(parse_text(format, &String::from_utf8_lossy(&bytes)).len() as u64)
}
