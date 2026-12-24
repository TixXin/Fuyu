use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use app_system_base::{Error, Result, store};
use fuyu_system_input::clipboard::{KEEP_BYTES, KEEP_CHANGES, KEEP_MS, Kind, Program};
use serde::{Deserialize, Serialize};

const SUFFIX: &str = "clip";
const STATE: &str = "state.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub seq: u64,
    pub at_ms: i64,
    pub remote: bool,
    pub written_by: Option<String>,
    pub program: Option<Program>,
    pub kinds: Vec<Kind>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    pub stamp: Stamp,
    pub private: bool,
    pub text: Option<String>,
    pub html: Option<String>,
    pub png: Option<Vec<u8>>,
    pub files: Vec<String>,
}

impl Entry {
    fn size(&self) -> usize {
        let text = self.text.as_ref().map_or(0, String::len);
        let html = self.html.as_ref().map_or(0, String::len);
        let png = self.png.as_ref().map_or(0, Vec::len);
        let files: usize = self.files.iter().map(String::len).sum();
        text + html + png + files
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct State {
    pub last: u64,
    pub version: u64,
    pub listening: bool,
}

#[derive(Serialize, Deserialize)]
struct Head {
    stamp: Stamp,
    text: Option<usize>,
    html: Option<usize>,
    png: Option<usize>,
    files: Vec<String>,
}

pub struct Kept {
    folder: PathBuf,
    entries: VecDeque<Arc<Entry>>,
    bytes: usize,
}

impl Kept {
    pub fn load(folder: PathBuf, now: i64) -> Self {
        let mut found = Vec::new();
        for file in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = file.path();
            let suffix = path.extension().and_then(|suffix| suffix.to_str());
            match suffix {
                Some(SUFFIX) => match read(&path) {
                    Some(entry) => found.push(entry),
                    None => drop(fs::remove_file(&path)),
                },
                Some("tmp") => drop(fs::remove_file(&path)),
                _ => {}
            }
        }
        found.sort_by_key(|entry| entry.stamp.seq);
        let bytes = found.iter().map(Entry::size).sum();
        let mut kept = Self {
            folder,
            entries: found.into_iter().map(Arc::new).collect(),
            bytes,
        };
        kept.purge(now);
        kept
    }

    pub fn state(&self) -> State {
        match store::load::<State>(&self.folder.join(STATE)) {
            store::Loaded::Ready(state) | store::Loaded::Restored(state) => state,
            _ => State::default(),
        }
    }

    pub fn remember(&self, state: State) -> Result<()> {
        store::save(&self.folder.join(STATE), &state)
    }

    pub fn last(&self) -> u64 {
        self.entries.back().map_or(0, |entry| entry.stamp.seq)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn push(&mut self, entry: Arc<Entry>, now: i64) -> Result<()> {
        if entry.private || entry.size() > KEEP_BYTES {
            return Ok(());
        }
        let written = write(&self.folder, &entry);
        self.bytes += entry.size();
        self.entries.push_back(entry);
        self.purge(now);
        written
    }

    pub fn purge(&mut self, now: i64) {
        let is_old = |entry: &Arc<Entry>| now.saturating_sub(entry.stamp.at_ms).abs() >= KEEP_MS;
        let (old, fresh): (VecDeque<_>, VecDeque<_>) = std::mem::take(&mut self.entries)
            .into_iter()
            .partition(is_old);
        self.entries = fresh;
        for entry in old {
            self.forget(&entry);
        }
        while self.entries.len() > KEEP_CHANGES || self.bytes > KEEP_BYTES {
            let Some(entry) = self.entries.pop_front() else {
                break;
            };
            self.forget(&entry);
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
        for file in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let path = file.path();
            let suffix = path.extension().and_then(|suffix| suffix.to_str());
            if matches!(suffix, Some(SUFFIX | "tmp")) {
                let _ = fs::remove_file(&path);
            }
        }
    }

    pub fn get(&self, seq: u64) -> Option<Arc<Entry>> {
        let found = self.entries.iter().find(|entry| entry.stamp.seq == seq);
        found.cloned()
    }

    pub fn after(&self, seq: u64) -> Vec<Arc<Entry>> {
        self.entries
            .iter()
            .filter(|entry| entry.stamp.seq > seq)
            .cloned()
            .collect()
    }

    fn forget(&mut self, entry: &Entry) {
        self.bytes -= entry.size();
        let _ = fs::remove_file(path(&self.folder, entry.stamp.seq));
    }
}

fn path(folder: &Path, seq: u64) -> PathBuf {
    folder.join(format!("{seq}.{SUFFIX}"))
}

fn write(folder: &Path, entry: &Entry) -> Result<()> {
    let failed = |error: std::io::Error| Error::failed(format!("{}: {error}", folder.display()));
    let head = Head {
        stamp: entry.stamp.clone(),
        text: entry.text.as_ref().map(String::len),
        html: entry.html.as_ref().map(String::len),
        png: entry.png.as_ref().map(Vec::len),
        files: entry.files.clone(),
    };
    let head = serde_json::to_vec(&head).map_err(|error| Error::failed(error.to_string()))?;
    let length = u32::try_from(head.len()).map_err(|error| Error::failed(error.to_string()))?;
    let mut bytes = length.to_le_bytes().to_vec();
    bytes.extend(head);
    for part in [
        entry.text.as_ref().map(String::as_bytes),
        entry.html.as_ref().map(String::as_bytes),
        entry.png.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        bytes.extend_from_slice(part);
    }
    fs::create_dir_all(folder).map_err(failed)?;
    let file = path(folder, entry.stamp.seq);
    let fresh = file.with_extension("tmp");
    let done = fs::write(&fresh, bytes).and_then(|()| fs::rename(&fresh, &file));
    done.map_err(|error| {
        let _ = fs::remove_file(&fresh);
        failed(error)
    })
}

fn read(path: &Path) -> Option<Entry> {
    let bytes = fs::read(path).ok()?;
    let (length, rest) = bytes.split_first_chunk::<4>()?;
    let length = u32::from_le_bytes(*length) as usize;
    let head: Head = serde_json::from_slice(rest.get(..length)?).ok()?;
    let mut rest = rest.get(length..)?;
    let mut take = |length: Option<usize>| -> Option<Option<Vec<u8>>> {
        let Some(length) = length else {
            return Some(None);
        };
        let (part, left) = rest.split_at_checked(length)?;
        rest = left;
        Some(Some(part.to_vec()))
    };
    let text = take(head.text)?.map(String::from_utf8).transpose().ok()?;
    let html = take(head.html)?.map(String::from_utf8).transpose().ok()?;
    let png = take(head.png)?;
    rest.is_empty().then_some(Entry {
        stamp: head.stamp,
        private: false,
        text,
        html,
        png,
        files: head.files,
    })
}
