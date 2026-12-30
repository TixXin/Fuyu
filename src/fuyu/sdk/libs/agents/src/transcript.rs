use fuyu_contracts_agents::transcript::{Entry, Missing, Page, Who};
use fuyu_plugin::api::{Caller, service};
use fuyu_system_base::Content;
use fuyu_system_data::fs::{Contents, Read, Stat, State, Status};

use crate::{mask::mask, record::Format, record::Limits, record::Reader};

/// The bytes of a record read at a time.
pub const CHUNK: u64 = 256 * 1024;
const MOST_CHUNK: u64 = 2 * 1024 * 1024;
const MOST_TEXT: usize = 96 * 1024;
const MOST_ENTRIES: usize = 40;
const MOST_ROUNDS: usize = 8;

service! {
    /// What [`page`] needs of `fs/v1`, so that a plugin that only reads records carries no more.
    pub trait Records as RecordsV1 = "fs/v1" {
        async fn read(Read) -> Contents;
        async fn stat(Stat) -> Vec<Status>;
    }
}

async fn size_of(fs: &dyn Records, path: &str) -> Option<u64> {
    let found = fs.stat(Caller::default(), Stat::new(vec![path.to_owned()])).await.ok()?;
    found.first().filter(|one| one.state == State::Present).map(|one| one.size)
}

async fn bytes(fs: &dyn Records, read: Read) -> Option<Vec<u8>> {
    match fs.read(Caller::default(), read).await.ok()?.content {
        Content::Bytes(bytes) => Some(bytes.0),
        Content::Text(text) => Some(text.into_bytes()),
        Content::Blob(_) => None,
    }
}

struct Said {
    entries: Vec<Entry>,
    before: u64,
}

fn said(format: Format, chunk: &[u8], start: u64) -> Option<Said> {
    let skipped = match start {
        0 => 0,
        _ => chunk.iter().position(|byte| *byte == b'\n').filter(|at| at + 1 < chunk.len())? + 1,
    };
    let limits = Limits { max_text_bytes: MOST_TEXT, ..Limits::default() };
    let mut reader = Reader::with_limits(format, limits);
    let mut found: Vec<Entry> = Vec::new();
    let mut at = start + skipped as u64;
    for line in chunk[skipped..].split_inclusive(|byte| *byte == b'\n') {
        if let Ok(text) = std::str::from_utf8(line) {
            reader.feed_line(text.trim_end_matches(['\r', '\n']));
        }
        for turn in reader.take_turns() {
            let at_ms = turn.started_ms.unwrap_or_default();
            for (who, body) in [(Who::User, turn.prompt), (Who::Agent, turn.reply)] {
                if body.text.is_empty() {
                    continue;
                }
                let entry = Entry::new().with_pos(at + 1).with_who(who).with_text(mask(&body.text)).with_at_ms(at_ms).with_cut(body.truncated);
                if found.last().is_none_or(|last| (last.who, &last.text) != (entry.who, &entry.text)) {
                    found.push(entry);
                }
            }
        }
        at += line.len() as u64;
    }
    let dropped = found.len().saturating_sub(MOST_ENTRIES);
    let before = match dropped {
        0 if start == 0 => 0,
        0 => start + skipped as u64,
        _ => found[dropped].pos - 1,
    };
    found.drain(..dropped);
    Some(Said { entries: found, before })
}

async fn back(fs: &dyn Records, path: &str, end: u64) -> Option<(Vec<u8>, u64)> {
    let mut pieces: Vec<Vec<u8>> = Vec::new();
    let mut start = end;
    loop {
        let from = start.saturating_sub(CHUNK);
        let read = Read::new(path.to_owned()).with_offset(from).with_length(Some(start - from));
        let piece = bytes(fs, read).await?;
        let newline = piece.iter().position(|byte| *byte == b'\n');
        let begins = from == 0 || newline.is_some_and(|at| at + 1 < piece.len() || !pieces.is_empty());
        start = from;
        pieces.insert(0, piece);
        if begins {
            return Some((pieces.concat(), start));
        }
        if end - start >= MOST_CHUNK {
            return Some((Vec::new(), start));
        }
    }
}

/// The page of the record at `path` that ends before the byte `before`, or the newest one when
/// that is 0. The file is read in pieces from there backwards, never as a whole.
pub async fn page(fs: &dyn Records, path: &str, format: Format, before: u64) -> Page {
    let gone = Page::new().with_missing(Some(Missing::Gone));
    let Some(size) = size_of(fs, path).await else { return gone };
    let mut end = if before == 0 { size } else { before.min(size) };
    for _ in 0..MOST_ROUNDS {
        let Some((chunk, start)) = back(fs, path, end).await else { return gone };
        match said(format, &chunk, start) {
            Some(found) if !found.entries.is_empty() || found.before == 0 => {
                return Page::new().with_entries(found.entries).with_before(found.before).with_missing(None);
            }
            Some(found) => end = found.before,
            None => end = start,
        }
        if end == 0 {
            break;
        }
    }
    Page::new().with_before(end)
}

#[cfg(test)]
mod tests;
