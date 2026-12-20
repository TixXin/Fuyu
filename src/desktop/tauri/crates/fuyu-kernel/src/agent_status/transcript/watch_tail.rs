use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
#[cfg(test)]
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{
    line_parser::{LineOutcome, LineParser},
    TranscriptBlock, TranscriptMessage,
};

const MAX_INCREMENTAL_BYTES: u64 = 4 * 1024 * 1024;
const OVERSIZED_SKIP_CHUNK_BYTES: usize = 64 * 1024;
const MAX_POLL_STEPS: usize = 8;
const OVERSIZED_LINE_PLACEHOLDER: &str = "[Message omitted: line exceeds 4 MB]";
const SEED_TAIL_BYTES: u64 = 64 * 1024;
const HEAD_FINGERPRINT_BYTES: usize = 256;

#[cfg(test)]
static BYTES_READ_FOR_TEST: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct FileIdentity {
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    head_len: usize,
    head_hash: [u8; 32],
}

pub(super) struct TailState {
    pub(super) path: PathBuf,
    pub(super) offset: u64,
    pub(super) identity: FileIdentity,
    pub(super) parser: LineParser,
    pub(super) skipping_oversized_line: bool,
    pub(super) stalled_at_len: Option<u64>,
}

fn hash_bytes(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize().into()
}

fn read_head(path: &Path, limit: usize) -> Option<Vec<u8>> {
    if limit == 0 {
        return Some(Vec::new());
    }
    let file = File::open(path).ok()?;
    let mut buf = Vec::with_capacity(limit);
    file.take(limit as u64).read_to_end(&mut buf).ok()?;
    Some(buf)
}

pub(super) fn capture_file_identity(path: &Path, meta: &fs::Metadata) -> Option<FileIdentity> {
    let want = usize::try_from(meta.len().min(HEAD_FINGERPRINT_BYTES as u64)).unwrap_or(HEAD_FINGERPRINT_BYTES);
    let head = read_head(path, want)?;
    Some(FileIdentity {
        #[cfg(unix)]
        dev: meta.dev(),
        #[cfg(unix)]
        ino: meta.ino(),
        head_len: head.len(),
        head_hash: hash_bytes(&head),
    })
}

pub(super) fn verify_same_file(tail: &mut TailState, meta: &fs::Metadata) -> bool {
    #[cfg(unix)]
    if meta.dev() != tail.identity.dev || meta.ino() != tail.identity.ino {
        return false;
    }
    if meta.len() < tail.identity.head_len as u64 {
        return false;
    }
    let want = usize::try_from(meta.len().min(HEAD_FINGERPRINT_BYTES as u64)).unwrap_or(HEAD_FINGERPRINT_BYTES);
    let Some(head) = read_head(&tail.path, want) else {
        return false;
    };
    if head.len() < tail.identity.head_len {
        return false;
    }
    if hash_bytes(&head[..tail.identity.head_len]) != tail.identity.head_hash {
        return false;
    }
    if head.len() > tail.identity.head_len {
        tail.identity.head_len = head.len();
        tail.identity.head_hash = hash_bytes(&head);
    }
    true
}

enum IncrementalStep {
    Lines { lines: Vec<String>, consumed: u64 },
    OversizedStart { consumed: u64 },
}

fn oversized_placeholder_message(seq: u64, now_ms: u64) -> TranscriptMessage {
    TranscriptMessage {
        id: format!("oversized-{seq}"),
        seq,
        role: "system".to_string(),
        blocks: vec![TranscriptBlock::Text {
            text: OVERSIZED_LINE_PLACEHOLDER.to_string(),
        }],
        model: None,
        effort: None,
        timestamp: i64::try_from(now_ms).ok(),
    }
}

pub(super) fn poll_tail_steps(
    tail: &mut TailState,
    file_len: u64,
    now_ms: u64,
    next_seq: &mut u64,
    outcomes: &mut Vec<LineOutcome>,
) -> Option<bool> {
    let mut progressed = false;
    for _ in 0..MAX_POLL_STEPS {
        if tail.offset >= file_len {
            break;
        }
        if tail.skipping_oversized_line {
            let (advanced, found_newline) = skip_oversized_until_newline(&tail.path, tail.offset, file_len)?;
            if advanced == 0 {
                break;
            }
            tail.offset += advanced;
            tail.stalled_at_len = None;
            progressed = true;
            if found_newline {
                tail.skipping_oversized_line = false;
            }
            continue;
        }
        match read_incremental_step(&tail.path, tail.offset, file_len)? {
            IncrementalStep::OversizedStart { consumed } => {
                tail.offset += consumed;
                tail.skipping_oversized_line = true;
                tail.stalled_at_len = None;
                progressed = true;
                *next_seq += 1;
                let seq = *next_seq;
                tail.parser.set_seq(seq);
                outcomes.push(LineOutcome {
                    message: Some(oversized_placeholder_message(seq, now_ms)),
                    turn_end: None,
                });
            }
            IncrementalStep::Lines { lines, consumed } => {
                if consumed == 0 {
                    tail.stalled_at_len = Some(file_len);
                    break;
                }
                tail.offset += consumed;
                tail.stalled_at_len = None;
                progressed = true;
                for line in lines {
                    let outcome = tail.parser.feed_line(&line);
                    if let Some(msg) = &outcome.message {
                        *next_seq = (*next_seq).max(msg.seq);
                    }
                    outcomes.push(outcome);
                }
                tail.parser.set_seq(*next_seq);
            }
        }
    }
    Some(progressed)
}

fn skip_oversized_until_newline(path: &Path, offset: u64, len: u64) -> Option<(u64, bool)> {
    let remaining = len.saturating_sub(offset);
    if remaining == 0 {
        return Some((0, false));
    }
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut buf = vec![0u8; OVERSIZED_SKIP_CHUNK_BYTES];
    let mut scanned = 0u64;
    while scanned < remaining {
        let want = usize::try_from((remaining - scanned).min(OVERSIZED_SKIP_CHUNK_BYTES as u64)).unwrap_or(OVERSIZED_SKIP_CHUNK_BYTES);
        let read = file.read(&mut buf[..want]).ok()?;
        if read == 0 {
            break;
        }
        #[cfg(test)]
        BYTES_READ_FOR_TEST.fetch_add(read as u64, Ordering::Relaxed);
        if let Some(pos) = buf[..read].iter().position(|byte| *byte == b'\n') {
            scanned += (pos + 1) as u64;
            return Some((scanned, true));
        }
        scanned += read as u64;
    }
    Some((scanned, false))
}

fn read_incremental_step(path: &Path, offset: u64, len: u64) -> Option<IncrementalStep> {
    let to_read = len.saturating_sub(offset).min(MAX_INCREMENTAL_BYTES);
    if to_read == 0 {
        return Some(IncrementalStep::Lines {
            lines: Vec::new(),
            consumed: 0,
        });
    }
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut bytes = Vec::with_capacity(usize::try_from(to_read).unwrap_or(0));
    file.take(to_read).read_to_end(&mut bytes).ok()?;
    #[cfg(test)]
    BYTES_READ_FOR_TEST.fetch_add(bytes.len() as u64, Ordering::Relaxed);

    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut consumed = 0usize;
    for (idx, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' {
            let slice = strip_cr(&bytes[start..idx]);
            if !slice.is_empty() {
                lines.push(String::from_utf8_lossy(slice).into_owned());
            }
            start = idx + 1;
            consumed = start;
        }
    }
    if start < bytes.len() {
        if start == 0 && bytes.len() as u64 >= MAX_INCREMENTAL_BYTES {
            return Some(IncrementalStep::OversizedStart {
                consumed: bytes.len() as u64,
            });
        }
        if offset + bytes.len() as u64 == len {
            let tail = strip_cr(&bytes[start..]);
            if let Ok(text) = std::str::from_utf8(tail) {
                let trimmed = text.trim();
                if !trimmed.is_empty() && serde_json::from_str::<Value>(trimmed).ok().is_some_and(|value| value.is_object()) {
                    lines.push(text.to_string());
                    consumed = bytes.len();
                }
            }
        }
    }
    Some(IncrementalStep::Lines {
        lines,
        consumed: consumed as u64,
    })
}

pub(super) fn compute_initial_offset(path: &Path, len: u64) -> Option<(u64, String)> {
    if len == 0 {
        return Some((0, String::new()));
    }
    let start = len.saturating_sub(SEED_TAIL_BYTES);
    let to_read = len.saturating_sub(start);
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::with_capacity(usize::try_from(to_read).unwrap_or(0));
    file.take(to_read).read_to_end(&mut bytes).ok()?;

    let actual_end = start + bytes.len() as u64;
    let offset = if bytes.ends_with(b"\n") {
        actual_end
    } else {
        let last_nl = bytes.iter().rposition(|byte| *byte == b'\n');
        let tail_start = last_nl.map_or(0, |pos| pos + 1);
        let tail = strip_cr(&bytes[tail_start..]);
        let complete = tail.iter().all(u8::is_ascii_whitespace)
            || std::str::from_utf8(tail)
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(text.trim()).ok())
                .is_some_and(|value| value.is_object());
        if complete {
            actual_end
        } else {
            start + tail_start as u64
        }
    };
    let text = String::from_utf8_lossy(&bytes);
    let seed = if start > 0 {
        text.split_once('\n').map_or_else(String::new, |(_, rest)| rest.to_string())
    } else {
        text.into_owned()
    };
    Some((offset, seed))
}

fn strip_cr(slice: &[u8]) -> &[u8] {
    slice.strip_suffix(b"\r").unwrap_or(slice)
}

#[cfg(test)]
pub(super) fn take_bytes_read_for_test() -> u64 {
    BYTES_READ_FOR_TEST.swap(0, Ordering::SeqCst)
}

#[cfg(test)]
pub(super) fn reset_bytes_read_for_test() {
    BYTES_READ_FOR_TEST.store(0, Ordering::SeqCst);
}
