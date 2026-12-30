use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{self, BufReader, BufWriter, Read, Write},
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

impl Head {
    fn size(&self) -> usize {
        let parts: usize = [self.text, self.html, self.png].into_iter().flatten().sum();
        let files: usize = self.files.iter().map(String::len).sum();
        parts + files
    }
}

#[derive(Clone)]
pub struct Slot {
    pub stamp: Stamp,
    size: usize,
    file: PathBuf,
    unsaved: Option<Arc<Entry>>,
}

impl Slot {
    pub fn entry(&self) -> Option<Entry> {
        match &self.unsaved {
            Some(entry) => Some(Entry::clone(entry)),
            None => read(&self.file).ok(),
        }
    }
}

pub struct Kept {
    folder: PathBuf,
    slots: VecDeque<Slot>,
    bytes: usize,
}

impl Kept {
    pub fn load(folder: PathBuf, now: i64) -> Self {
        let mut found = Vec::new();
        for file in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = file.path();
            let suffix = path.extension().and_then(|suffix| suffix.to_str());
            match suffix {
                Some(SUFFIX) => match open(&path) {
                    Ok((head, _)) => found.push(Slot {
                        size: head.size(),
                        stamp: head.stamp,
                        file: path,
                        unsaved: None,
                    }),
                    Err(_) => drop(fs::remove_file(&path)),
                },
                Some("tmp") => drop(fs::remove_file(&path)),
                _ => {}
            }
        }
        found.sort_by_key(|slot| slot.stamp.seq);
        let bytes = found.iter().map(|slot| slot.size).sum();
        let mut kept = Self {
            folder,
            slots: found.into(),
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
        self.slots.back().map_or(0, |slot| slot.stamp.seq)
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn push(&mut self, entry: Arc<Entry>, now: i64) -> Result<()> {
        let size = entry.size();
        if entry.private || size > KEEP_BYTES {
            return Ok(());
        }
        let written = write(&self.folder, &entry);
        self.bytes += size;
        self.slots.push_back(Slot {
            stamp: entry.stamp.clone(),
            size,
            file: path(&self.folder, entry.stamp.seq),
            unsaved: written.is_err().then_some(entry),
        });
        self.purge(now);
        written
    }

    pub fn purge(&mut self, now: i64) {
        let is_old = |slot: &Slot| now.saturating_sub(slot.stamp.at_ms).abs() >= KEEP_MS;
        let (old, fresh): (VecDeque<_>, VecDeque<_>) = std::mem::take(&mut self.slots)
            .into_iter()
            .partition(is_old);
        self.slots = fresh;
        for slot in old {
            self.forget(&slot);
        }
        while self.slots.len() > KEEP_CHANGES || self.bytes > KEEP_BYTES {
            let Some(slot) = self.slots.pop_front() else {
                break;
            };
            self.forget(&slot);
        }
    }

    pub fn clear(&mut self) {
        self.slots.clear();
        self.bytes = 0;
        for file in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let path = file.path();
            let suffix = path.extension().and_then(|suffix| suffix.to_str());
            if matches!(suffix, Some(SUFFIX | "tmp")) {
                let _ = fs::remove_file(&path);
            }
        }
    }

    pub fn get(&self, seq: u64) -> Option<Slot> {
        let found = self.slots.iter().find(|slot| slot.stamp.seq == seq);
        found.cloned()
    }

    pub fn after(&self, seq: u64) -> Vec<Slot> {
        self.slots
            .iter()
            .filter(|slot| slot.stamp.seq > seq)
            .cloned()
            .collect()
    }

    fn forget(&mut self, slot: &Slot) {
        self.bytes -= slot.size;
        let _ = fs::remove_file(&slot.file);
    }
}

fn path(folder: &Path, seq: u64) -> PathBuf {
    folder.join(format!("{seq}.{SUFFIX}"))
}

fn write(folder: &Path, entry: &Entry) -> Result<()> {
    let failed = |error: io::Error| Error::failed(format!("{}: {error}", folder.display()));
    let head = Head {
        stamp: entry.stamp.clone(),
        text: entry.text.as_ref().map(String::len),
        html: entry.html.as_ref().map(String::len),
        png: entry.png.as_ref().map(Vec::len),
        files: entry.files.clone(),
    };
    let head = serde_json::to_vec(&head).map_err(|error| Error::failed(error.to_string()))?;
    let length = u32::try_from(head.len()).map_err(|error| Error::failed(error.to_string()))?;
    fs::create_dir_all(folder).map_err(failed)?;
    let file = path(folder, entry.stamp.seq);
    let fresh = file.with_extension("tmp");
    let fill = || -> io::Result<()> {
        let mut out = BufWriter::new(File::create(&fresh)?);
        out.write_all(&length.to_le_bytes())?;
        out.write_all(&head)?;
        for part in [
            entry.text.as_ref().map(String::as_bytes),
            entry.html.as_ref().map(String::as_bytes),
            entry.png.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            out.write_all(part)?;
        }
        out.flush()
    };
    let done = fill().and_then(|()| fs::rename(&fresh, &file));
    done.map_err(|error| {
        let _ = fs::remove_file(&fresh);
        failed(error)
    })
}

fn open(path: &Path) -> io::Result<(Head, BufReader<File>)> {
    let file = File::open(path)?;
    let whole = file.metadata()?.len();
    let mut file = BufReader::new(file);
    let mut length = [0; 4];
    file.read_exact(&mut length)?;
    let length = u64::from(u32::from_le_bytes(length));
    let mut head = Vec::new();
    file.by_ref().take(length).read_to_end(&mut head)?;
    let head: Head = serde_json::from_slice(&head)?;
    let end = [head.text, head.html, head.png]
        .into_iter()
        .flatten()
        .try_fold(4 + length, |end, part| end.checked_add(part as u64));
    if end != Some(whole) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok((head, file))
}

fn read(path: &Path) -> io::Result<Entry> {
    let (head, mut file) = open(path)?;
    let mut bytes = |length: usize| -> io::Result<Vec<u8>> {
        let mut bytes = vec![0; length];
        file.read_exact(&mut bytes)?;
        Ok(bytes)
    };
    let mut string = |length| String::from_utf8(bytes(length)?).map_err(io::Error::other);
    let text = head.text.map(&mut string).transpose()?;
    let html = head.html.map(string).transpose()?;
    let png = head.png.map(bytes).transpose()?;
    Ok(Entry {
        stamp: head.stamp,
        private: false,
        text,
        html,
        png,
        files: head.files,
    })
}
