use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{Contents, Exports, Plan, current::{Current, FAVORITES, NOTES, SNIPPETS, TODOS, damaged}, stage_with};
use crate::{backup, files, history};

const JOURNAL: &str = "todos.json";
const CLIPBOARD: &str = "clipboard-history.db";
const LINKS: &str = "clipboard-links.json";
const RECEIPT: &str = "return.json";
const MANUAL: &str = "fuyu-clipboard.json";
const SOURCES: [&str; 8] = ["settings.json", "settings-sync-meta.json", JOURNAL, "todos.json.bak", CLIPBOARD, "clipboard-history.db-wal", "clipboard-history.json", LINKS];

type Digests = BTreeMap<String, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Todos,
    Notes,
    Snippets,
    Favorites,
}

impl Group {
    fn database(self) -> &'static str {
        match self {
            Self::Todos => TODOS,
            Self::Notes => NOTES,
            Self::Snippets => SNIPPETS,
            Self::Favorites => FAVORITES,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    KeepCurrent,
    ImportOld,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Review {
    pub changed: BTreeSet<Group>,
    pub both: BTreeSet<Group>,
}

impl Review {
    pub fn resolve(&self, choices: &BTreeMap<Group, Choice>) -> io::Result<BTreeSet<Group>> {
        if self.both.iter().any(|group| !choices.contains_key(group)) {
            return Err(io::Error::other("请先选择保留哪一份 / Choose which copy to keep"));
        }
        Ok(self.changed.iter().copied().filter(|group| choices.get(group) != Some(&Choice::KeepCurrent)).collect())
    }
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    contents: Contents,
    original: Digests,
    restored: Digests,
    current: Digests,
    manual: Option<String>,
}

pub struct Prepared {
    pub id: String,
    pub contents: Contents,
    destination: PathBuf,
    receipt: Receipt,
}

fn fingerprints(folder: &Path, names: impl IntoIterator<Item = String>) -> io::Result<Digests> {
    let mut digests = Digests::new();
    for name in names {
        let path = folder.join(&name);
        match fs::symlink_metadata(&path) {
            Ok(info) if info.is_file() && info.len() == 0 && name.ends_with("-wal") => {}
            Ok(info) if info.is_file() => {
                digests.insert(name, history::digest(&path)?);
            }
            Ok(_) => return Err(damaged()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(digests)
}

fn journal_parts(home: &Path, digests: &mut Digests) -> io::Result<()> {
    let raw = digests.get(JOURNAL).or_else(|| digests.get("todos.json.bak")).cloned();
    let Some(raw) = raw else { return Ok(()) };
    let doc = super::original(home, JOURNAL);
    for (part, keys, field) in [
        ("tasks", ["todos", "scheduled"], "todos"),
        ("notes", ["notes", "dailyNote"], "dailyNote"),
    ] {
        let sum = match &doc {
            Ok(doc) => {
                let dates = doc.get("archives").and_then(serde_json::Value::as_array).into_iter().flatten()
                    .map(|archive| (&archive["date"], &archive[field])).collect::<Vec<_>>();
                files::sha256(&serde_json::to_vec(&(doc.get("date"), keys.map(|key| doc.get(key)), dates))?)
            }
            Err(_) => raw.clone(),
        };
        digests.insert(part.into(), sum);
    }
    Ok(())
}

fn originals(home: &Path) -> io::Result<Digests> {
    let mut old = fingerprints(home, SOURCES.map(str::to_owned))?;
    journal_parts(home, &mut old)?;
    Ok(old)
}

fn current(data: &Path) -> io::Result<Digests> {
    let names = [TODOS, NOTES, SNIPPETS, FAVORITES].into_iter().flat_map(|name| [name.to_owned(), format!("{name}-wal")]);
    fingerprints(&data.join("engine/data"), names)
}

pub fn stage_current(home: &Path, data: &Path, destination: &Path, plan: &Plan) -> io::Result<Prepared> {
    files::folders(destination)?;
    if fs::canonicalize(home)? == fs::canonicalize(destination)? || !fs::symlink_metadata(destination)?.is_dir() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    backup::available(destination)?;
    let original = originals(home)?;
    let before = current(data)?;
    let mut exports = Current::read(data, plan.now_ms)?;
    if exports.includes_clipboard() && !original.contains_key(CLIPBOARD) && original.contains_key("clipboard-history.json") {
        exports.manual = true;
    }
    let save = |exports: &Current| {
        stage_with(home, destination, plan, exports, |folder| {
            let manual = if exports.manual {
                let bytes = exports.manual_export()?;
                files::write(&folder.join(MANUAL), &bytes)?;
                Some(files::sha256(&bytes))
            } else {
                None
            };
            let manifest = backup::manifest(folder).ok_or_else(damaged)?;
            let mut restored = original.clone();
            for entry in manifest.files {
                if entry.path == CLIPBOARD {
                    restored.remove("clipboard-history.db-wal");
                }
                if SOURCES.contains(&entry.path.as_str()) {
                    restored.insert(entry.path, entry.sha256);
                }
            }
            if folder.join("files").join(JOURNAL).try_exists()? {
                journal_parts(&folder.join("files"), &mut restored)?;
            }
            if originals(home)? != original || current(data)? != before {
                return Err(io::Error::other("data changed during export"));
            }
            let receipt = Receipt {
                contents: exports.contents(), original: original.clone(), restored, current: before.clone(), manual,
            };
            files::write(&folder.join(RECEIPT), &serde_json::to_vec(&receipt)?)
        })
    };
    let id = match save(&exports) {
        Err(error) if error.kind() == io::ErrorKind::FileTooLarge && exports.includes_clipboard() => {
            exports.manual = true;
            save(&exports)?
        }
        result => result?,
    };
    Prepared::open(destination, &id)
}

impl Prepared {
    fn unchanged(&self, home: &Path, data: &Path) -> io::Result<()> {
        if let Some(file) = self.manual_clipboard()
            && Some(history::digest(&file)?) != self.receipt.manual
        {
            return Err(damaged());
        }
        if originals(home)? != self.receipt.original || current(data)? != self.receipt.current {
            return Err(io::Error::other("数据已变化，请重新准备 / Data changed. Prepare another copy."));
        }
        Ok(())
    }

    pub fn open(destination: &Path, id: &str) -> io::Result<Self> {
        if !backup::is_id(id) {
            return Err(damaged());
        }
        let folder = destination.join(backup::FOLDER).join(id);
        let receipt: Receipt = serde_json::from_slice(&files::read(&folder.join(RECEIPT))?.ok_or_else(damaged)?)?;
        Ok(Self { id: id.to_owned(), contents: receipt.contents.clone(), destination: destination.to_owned(), receipt })
    }

    pub fn manual_clipboard(&self) -> Option<PathBuf> {
        self.contents.manual_clipboard.then(|| self.destination.join(backup::FOLDER).join(&self.id).join(MANUAL))
    }

    pub fn install(&self, home: &Path, data: &Path, run: impl FnOnce() -> io::Result<bool>) -> io::Result<bool> {
        if fs::canonicalize(home)? == fs::canonicalize(&self.destination)? || !backup::is_id(&self.id) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        backup::available(home)?;
        backup::available(&self.destination)?;
        self.unchanged(home, data)?;
        backup::verify_return(&self.destination, &self.id)?;
        if !run()? {
            return Ok(false);
        }
        self.unchanged(home, data)?;
        backup::verify_return(&self.destination, &self.id)?;
        let receipt = self.destination.join("returned.json");
        let previous = files::read(&receipt)?;
        files::write(&receipt, &serde_json::to_vec(&self.receipt)?)?;
        if let Err(error) = backup::ask_restore(&self.destination, &self.id) {
            match previous {
                Some(bytes) => files::write(&receipt, &bytes)?,
                None => files::remove(&receipt)?,
            }
            return Err(error);
        }
        Ok(true)
    }

    pub fn review(&self, home: &Path, data: &Path) -> io::Result<Review> {
        self.receipt.review(home, data)
    }
}

pub fn review_return(destination: &Path, home: &Path, data: &Path) -> io::Result<Option<Review>> {
    let Some(bytes) = files::read(&destination.join("returned.json"))? else { return Ok(None) };
    serde_json::from_slice::<Receipt>(&bytes)?.review(home, data).map(Some)
}

impl Receipt {
    fn review(&self, home: &Path, data: &Path) -> io::Result<Review> {
        let old = originals(home)?;
        let new = current(data)?;
        let mut review = Review::default();
        for group in [Group::Todos, Group::Notes, Group::Snippets, Group::Favorites] {
            let unchanged = |names: &[&str]| {
                [&self.original, &self.restored].iter().any(|expected| {
                    names.iter().all(|name| old.get(*name) == expected.get(*name))
                })
            };
            let same = match group {
                Group::Todos => unchanged(&["tasks"]),
                Group::Notes => unchanged(&["notes"]),
                Group::Snippets | Group::Favorites => {
                    unchanged(&[CLIPBOARD, "clipboard-history.db-wal", "clipboard-history.json"])
                        && (group != Group::Snippets || unchanged(&[LINKS]))
                }
            };
            if same {
                continue;
            }
            review.changed.insert(group);
            let name = group.database();
            if [name.to_owned(), format!("{name}-wal")].iter().any(|key| new.get(key) != self.current.get(key)) {
                review.both.insert(group);
            }
        }
        Ok(review)
    }
}
