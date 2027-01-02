//! Reads the conversations an agent keeps on disk, for the agents whose hooks say too little.

use std::sync::Arc;

use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::api::Caller;
use fuyu_system_base::{
    Content,
    timer::{Pace, Timer},
};
use fuyu_system_data::fs::{At, Fs, Kind, MAX_STAT, Read, Stat, State, Status as FileStatus};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::map::Map;
use crate::{
    harness::Harness,
    headline::headline,
    hook::{Body, first_line},
    sessions::{self, DETAIL, PROMPT, QUIET_MS, TITLE},
};

/// How far back a conversation is still listed.
pub const WINDOW_MS: u64 = 24 * 3_600_000;
/// The most bytes read from the end of a file.
pub const TAIL: u64 = 256 << 10;
const STALE_MS: u64 = 30 * 60_000;
const SAME_TURN_MS: u64 = 2_000;
const LIMIT: usize = 50;
const TELLING: [&str; 8] = ["command", "file_path", "target_file", "path", "pattern", "url", "query", "description"];

/// The size and the time of a file, `None` when there is no such file. The time is 0 when unknown.
pub type Stamp = Option<(u64, u64)>;

/// One conversation an agent keeps on disk, before it is read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chat {
    /// Its id, when the listing already says it.
    pub id: String,
    /// The folder it works in, when the listing already says it.
    pub folder: String,
    /// The files that hold it. Their sizes and times say whether to read it again.
    pub files: Vec<String>,
}

/// What a conversation on disk says now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recorded {
    /// The agent's own id of the conversation, the one its hooks send.
    pub id: String,
    /// The folder it works in.
    pub folder: String,
    /// The name the agent or the user gave it; empty when there is none.
    pub title: String,
    /// The last thing the user typed.
    pub prompt: String,
    /// The tool it is using, or how its reply begins.
    pub detail: String,
    /// Its last reply.
    pub reply: String,
    /// What the agent itself says the turn comes down to; empty when it does not.
    pub closing: String,
    /// What it is doing, when the records say.
    pub status: Option<Status>,
    /// When the turn last moved.
    pub at_ms: u64,
    /// When the turn began.
    pub turn_ms: u64,
    /// Not to be listed: archived, or a conversation of a sub agent.
    pub hidden: bool,
    /// The file that holds it, for an agent whose [`Harness::known`] reads it.
    pub record: String,
    /// Which of [`Harness::AGENTS`] it is of; empty for a plugin of one agent.
    pub agent: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Scanned {
    pub folder: String,
    pub present: bool,
    pub stamps: Map<Vec<Stamp>>,
    pub found: Vec<Recorded>,
}

async fn inside(fs: &dyn Fs, path: &str, kind: Kind) -> Vec<String> {
    let Ok(listing) = fs.list(Caller::default(), At::new(path.to_owned())).await else { return Vec::new() };
    let entries = listing.entries.into_iter().filter(|one| one.kind == kind);
    entries.map(|one| format!("{path}/{}", one.name)).collect()
}

/// The folders in a folder, with their full paths; none when it cannot be listed.
pub async fn folders(fs: &dyn Fs, path: &str) -> Vec<String> {
    inside(fs, path, Kind::Dir).await
}

/// The files in a folder, with their full paths; none when it cannot be listed.
pub async fn files(fs: &dyn Fs, path: &str) -> Vec<String> {
    inside(fs, path, Kind::File).await
}

/// The last part of a path.
pub fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).find(|part| !part.is_empty()).unwrap_or(path)
}

/// What a message says: a text, or the text parts of a list of parts.
pub fn said(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => {
            let texts = parts.iter().filter(|part| part["type"].as_str().is_none_or(|kind| kind == "text"));
            texts.filter_map(|part| part["text"].as_str()).collect::<Vec<_>>().join("\n")
        }
        _ => String::new(),
    }
}

/// A tool call in one line: its name and the argument that says most. `arguments` is an object,
/// or the text of one.
pub fn tool_line(name: &str, arguments: &Value) -> String {
    let arguments = match arguments {
        Value::String(text) => serde_json::from_str(text).unwrap_or(Value::Null),
        other => other.clone(),
    };
    let what = TELLING.iter().find_map(|key| arguments[*key].as_str().filter(|text| !text.is_empty()));
    format!("{name} {}", what.unwrap_or_default()).trim_end().to_owned()
}

async fn bytes(fs: &dyn Fs, read: Read) -> Option<Vec<u8>> {
    match fs.read(Caller::default(), read).await.ok()?.content {
        Content::Bytes(bytes) => Some(bytes.0),
        Content::Text(text) => Some(text.into_bytes()),
        Content::Blob(_) => None,
    }
}

/// The beginning of a text file: the whole lines within its first `limit` bytes.
pub async fn head(fs: &dyn Fs, path: &str, limit: u64) -> Option<String> {
    let read = Read::new(path.to_owned()).with_length(Some(limit));
    let bytes = bytes(fs, read).await?;
    let end =
        if u64::try_from(bytes.len()).ok()? < limit { bytes.len() } else { bytes.iter().rposition(|byte| *byte == b'\n')? + 1 };
    Some(String::from_utf8_lossy(&bytes[..end]).into_owned())
}

async fn statuses(fs: &dyn Fs, paths: &[String]) -> Vec<Option<FileStatus>> {
    let mut found = Vec::with_capacity(paths.len());
    for chunk in paths.chunks(MAX_STAT) {
        let answer = fs.stat(Caller::default(), Stat::new(chunk.to_vec())).await.unwrap_or_default();
        found.extend((0..chunk.len()).map(|at| answer.get(at).filter(|one| one.state == State::Present).cloned()));
    }
    found
}

/// The size and time of each file, in the order asked.
pub async fn look(fs: &dyn Fs, paths: &[String]) -> Vec<Stamp> {
    let stamp = |status: FileStatus| {
        let at = status.modified_ms.and_then(|ms| u64::try_from(ms).ok()).unwrap_or(0);
        (status.kind == Some(Kind::File)).then_some((status.size, at))
    };
    statuses(fs, paths).await.into_iter().map(|status| status.and_then(stamp)).collect()
}

/// The end of a text file: at most `limit` bytes of it, from the start of a line.
pub async fn tail(fs: &dyn Fs, path: &str, limit: u64) -> Option<String> {
    let (size, _) = look(fs, &[path.to_owned()]).await.pop().flatten()?;
    let offset = size.saturating_sub(limit);
    let read = Read::new(path.to_owned()).with_offset(offset).with_length(Some(limit));
    let bytes = bytes(fs, read).await?;
    let from = if offset == 0 { 0 } else { bytes.iter().position(|byte| *byte == b'\n')? + 1 };
    Some(String::from_utf8_lossy(&bytes[from..]).into_owned())
}

/// Milliseconds since the Unix epoch, from a number of them or an ISO 8601 text.
pub fn timestamp(value: &Value) -> Option<u64> {
    crate::record::time::parse_timestamp_ms(value)
}

/// The values of the lines of a file that holds one JSON value a line; other lines are skipped.
pub fn lines(text: &str) -> impl Iterator<Item = Value> {
    text.lines().filter_map(|line| serde_json::from_str(line.trim_start_matches('\u{feff}')).ok())
}

pub(crate) async fn scan<H: Harness>(
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
    folder: String,
    since: u64,
    known: Map<Vec<Stamp>>,
) -> Scanned {
    let one = H::AGENTS.is_empty();
    if one {
        let records = format!("{folder}/{}", H::RECORDS);
        let there = statuses(&*fs, &[records]).await.pop().flatten();
        if there.is_none_or(|status| status.kind != Some(Kind::Dir)) {
            return Scanned { folder, ..Scanned::default() };
        }
    }
    let chats = H::chats(fs.clone(), folder.clone()).await;
    let paths: Vec<String> = chats.iter().flat_map(|chat| chat.files.iter().cloned()).collect();
    let mut stamps = look(&*fs, &paths).await.into_iter();
    let mut rows: Vec<(u64, Chat, Vec<Stamp>)> = Vec::new();
    for chat in chats {
        let its: Vec<Stamp> = stamps.by_ref().take(chat.files.len()).collect();
        let Some(newest) = its.iter().flatten().map(|(_, at)| *at).max() else { continue };
        let at = rows.partition_point(|(other, ..)| *other >= newest);
        if (newest == 0 || newest >= since) && at < LIMIT {
            rows.truncate(LIMIT - 1);
            rows.insert(at, (newest, chat, its));
        }
    }
    let mut pace = Pace::new(timer);
    let mut scanned = Scanned { folder, present: one, ..Scanned::default() };
    for (newest, chat, its) in rows {
        let Some(key) = chat.files.first().cloned() else { continue };
        if known.get(&key) != Some(&its) {
            let bytes: u64 = its.iter().flatten().map(|(size, _)| (*size).min(TAIL)).sum();
            pace.spend(usize::try_from(bytes).unwrap_or(usize::MAX)).await;
            let found = H::record(fs.clone(), chat).await;
            scanned.found.extend(found.map(|mut one| {
                if one.at_ms == 0 {
                    one.at_ms = newest;
                }
                one
            }));
        }
        scanned.stamps.insert(key, its);
    }
    scanned
}

/// Puts what the records say into the list. What a hook said later stays.
pub(crate) fn merge(list: &mut Vec<Session>, found: Vec<Recorded>, now: u64) {
    for one in found {
        if one.id.is_empty() {
            continue;
        }
        if one.hidden {
            list.retain(|session| session.id != one.id);
            continue;
        }
        let (at, newer) = match list.iter().position(|session| session.id == one.id) {
            Some(at) => (at, one.at_ms > list[at].updated_ms),
            None => {
                if now.saturating_sub(one.at_ms) >= WINDOW_MS {
                    continue;
                }
                list.push(Session::new(one.id.clone()).with_started_ms(one.at_ms));
                (list.len() - 1, true)
            }
        };
        let session = &mut list[at];
        if !one.agent.is_empty() {
            session.agent.clone_from(&one.agent);
        }
        if !one.title.is_empty() {
            session.title = headline(&one.title, TITLE);
        } else if session.title.is_empty() {
            session.title = headline(&one.prompt, TITLE);
        }
        if session.folder.is_empty() {
            session.folder = one.folder;
        }
        if session.record.is_empty() {
            session.record = one.record;
        }
        let over = matches!(one.status, Some(Status::Done | Status::Failed | Status::Idle));
        let missed = over && session.status == Status::Working && one.at_ms >= session.turn_ms && now.saturating_sub(session.updated_ms) >= QUIET_MS;
        let runs = session.status == Status::Working && one.status == Some(Status::Working);
        if runs && one.turn_ms > 0 && one.at_ms >= session.turn_ms && one.turn_ms.abs_diff(session.turn_ms) > SAME_TURN_MS {
            session.turn_ms = one.turn_ms;
        }
        let same = !newer && session.status == Status::Done && one.status == Some(Status::Done) && one.at_ms >= session.turn_ms;
        if same && !one.closing.is_empty() {
            session.last_reply = sessions::comes_to(&one.closing, &one.reply, session.your_turn);
        }
        if !newer && !missed {
            continue;
        }
        let ending = Body { last_assistant_message: one.reply.clone(), ..Body::default() };
        let status = one.status.map(|status| match status {
            Status::Done if ending.waits_for_itself() => Status::Working,
            other => other,
        });
        let status = status.map(|status| match status {
            Status::Working if now.saturating_sub(one.at_ms) >= STALE_MS => Status::Idle,
            other => other,
        });
        if status == Some(Status::Working) {
            session.ended = false;
        }
        if let Some(status) = status
            && !session.ended
        {
            session.status = status;
        }
        session.your_turn = session.status == Status::Done && ending.your_turn();
        if session.status == Status::Done && !one.reply.trim().is_empty() {
            session.last_reply = sessions::comes_to(&one.closing, &one.reply, session.your_turn);
        }
        session.updated_ms = one.at_ms;
        if !one.prompt.is_empty() {
            session.last_prompt = first_line(&one.prompt, PROMPT);
        }
        if !one.detail.is_empty() {
            session.detail = first_line(&one.detail, DETAIL);
        }
        if one.turn_ms > 0 {
            session.turn_ms = one.turn_ms;
        }
        if !one.reply.trim().is_empty() {
            session.reply_end = sessions::ending(&one.reply);
        }
    }
    sessions::trim(list);
}
