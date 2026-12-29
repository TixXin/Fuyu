use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

use serde_json::Value;

use crate::{files, lock};

const BEFORE: &str = "before-";
const MOST_BEFORE: usize = 3;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum FileVersion {
    #[default]
    Missing,
    Present {
        len: u64,
        modified: Option<SystemTime>,
        hash: (u64, u64),
    },
}

fn hash_bytes(bytes: &[u8]) -> (u64, u64) {
    let mut a: u64 = 0xcbf29ce484222325;
    let mut b: u64 = 0x84222325cbf29ce4;
    for &byte in bytes {
        a ^= u64::from(byte);
        a = a.wrapping_mul(0x100000001b3);
        b = b.rotate_left(7) ^ u64::from(byte);
        b = b.wrapping_mul(0x9e3779b97f4a7c15);
    }
    (a, b)
}

impl FileVersion {
    fn of_bytes(path: &Path, bytes: &[u8]) -> Self {
        let modified = std::fs::metadata(path).and_then(|meta| meta.modified()).ok();
        Self::Present {
            len: bytes.len() as u64,
            modified,
            hash: hash_bytes(bytes),
        }
    }
}

pub(crate) enum DiskChange<T> {
    Unchanged,
    Changed(T, FileVersion),
    Missing,
    Unreadable(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Loaded {
    Fresh,
    Whole,
    Partly { skipped: Vec<String> },
    Remembered { broken: String },
    Unreadable { error: String },
}

#[derive(Debug, Default)]
pub struct Paper {
    path: PathBuf,
    frozen: bool,
    partly: bool,
    version: Mutex<FileVersion>,
}

pub trait Written: Default {
    fn parse(bytes: &[u8]) -> Option<Self>;

    fn skipped(&self) -> Vec<String> {
        Vec::new()
    }
}

impl Written for BTreeMap<String, Value> {
    fn parse(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes).ok()
    }
}

pub(crate) fn last(path: &Path) -> PathBuf {
    path.with_extension("last.json")
}

fn remember(path: &Path, bytes: &[u8]) {
    let last = last(path);
    if !files::read(&last).is_ok_and(|now| now.as_deref() == Some(bytes)) {
        let _ = files::write(&last, bytes);
    }
}

impl Paper {
    pub fn open<T: Written>(path: PathBuf) -> (Self, T, Loaded) {
        Self::open_with(path, files::write)
    }

    fn open_with<T: Written>(
        path: PathBuf,
        save_aside: impl FnOnce(&Path, &[u8]) -> io::Result<()>,
    ) -> (Self, T, Loaded) {
        let before = || files::read(&last(&path)).ok().flatten();
        let remembered = || before().and_then(|bytes| T::parse(&bytes));
        let mut frozen = false;
        let mut version = FileVersion::Missing;
        let (written, loaded) = match files::read(&path) {
            Ok(None) => match remembered() {
                Some(written) => {
                    let broken = "missing".into();
                    (written, Loaded::Remembered { broken })
                }
                None => (T::default(), Loaded::Fresh),
            },
            Ok(Some(bytes)) => {
                version = FileVersion::of_bytes(&path, &bytes);
                match T::parse(&bytes) {
                    Some(written) => match written.skipped() {
                        skipped if skipped.is_empty() => {
                            remember(&path, &bytes);
                            (written, Loaded::Whole)
                        }
                        skipped => (written, Loaded::Partly { skipped }),
                    },
                    None => {
                        let aside = path.with_extension(format!("broken-{}.json", files::now_ms()));
                        match save_aside(&aside, &bytes) {
                            Ok(()) => {
                                let broken = aside.display().to_string();
                                (
                                    remembered().unwrap_or_default(),
                                    Loaded::Remembered { broken },
                                )
                            }
                            Err(error) => {
                                frozen = true;
                                let error = format!(
                                    "could not back up damaged file to {}: {error}",
                                    aside.display()
                                );
                                (
                                    remembered().unwrap_or_default(),
                                    Loaded::Unreadable { error },
                                )
                            }
                        }
                    }
                }
            }
            Err(error) => {
                frozen = true;
                let error = error.to_string();
                (
                    remembered().unwrap_or_default(),
                    Loaded::Unreadable { error },
                )
            }
        };
        let partly = matches!(loaded, Loaded::Partly { .. });
        let paper = Self {
            path,
            frozen,
            partly,
            version: Mutex::new(version),
        };
        (paper, written, loaded)
    }

    pub(crate) fn disk_change<T: Written>(&self) -> DiskChange<T> {
        if self.frozen {
            return DiskChange::Unchanged;
        }
        match files::read(&self.path) {
            Ok(None) => {
                if *lock(&self.version) == FileVersion::Missing {
                    DiskChange::Unchanged
                } else {
                    DiskChange::Missing
                }
            }
            Ok(Some(bytes)) => {
                let current = FileVersion::of_bytes(&self.path, &bytes);
                if current == *lock(&self.version) {
                    return DiskChange::Unchanged;
                }
                match T::parse(&bytes) {
                    Some(written) => DiskChange::Changed(written, current),
                    None => DiskChange::Unreadable(
                        "the settings file changed externally and could not be parsed".to_owned(),
                    ),
                }
            }
            Err(error) => DiskChange::Unreadable(error.to_string()),
        }
    }

    pub(crate) fn record_version(&self, version: FileVersion) {
        *lock(&self.version) = version;
    }

    pub fn set_aside(&self, bytes: &[u8]) -> io::Result<PathBuf> {
        self.may_write()?;
        let aside = self
            .path
            .with_extension(format!("{BEFORE}{}.json", files::now_ms()));
        files::write(&aside, bytes)?;
        self.forget_older();
        Ok(aside)
    }

    fn forget_older(&self) {
        let stem = self.path.file_stem().unwrap_or_default().to_string_lossy();
        let start = format!("{stem}.{BEFORE}");
        let is_ours = |name: &str| {
            let time = name
                .strip_prefix(&start)
                .and_then(|rest| rest.strip_suffix(".json"));
            time.is_some_and(|time| time.parse::<u64>().is_ok())
        };
        let entries = self.path.parent().and_then(|folder| folder.read_dir().ok());
        let mut kept: Vec<PathBuf> = entries
            .into_iter()
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| {
                path.file_name()
                    .is_some_and(|name| is_ours(&name.to_string_lossy()))
            })
            .collect();
        kept.sort();
        let older = kept.len().saturating_sub(MOST_BEFORE);
        for path in &kept[..older] {
            let _ = std::fs::remove_file(path);
        }
    }

    fn may_write(&self) -> io::Result<()> {
        if self.frozen {
            let name = self.path.file_name().unwrap_or_default().to_string_lossy();
            return Err(io::Error::other(format!(
                "{name} could not be read, so it is not overwritten"
            )));
        }
        Ok(())
    }

    pub fn save(&self, bytes: &[u8]) -> io::Result<()> {
        self.may_write()?;
        files::write(&self.path, bytes)?;
        self.record_version(FileVersion::of_bytes(&self.path, bytes));
        if !self.partly {
            remember(&self.path, bytes);
        }
        Ok(())
    }
}

impl Loaded {
    pub fn trouble(&self, what: &str) -> Option<String> {
        match self {
            Self::Fresh | Self::Whole => None,
            Self::Partly { skipped } => Some(format!(
                "some of {what} could not be understood: {}",
                skipped.join(", ")
            )),
            Self::Remembered { broken } => Some(format!(
                "{what} was damaged ({broken}), so the last good one is used"
            )),
            Self::Unreadable { error } => Some(format!(
                "{what} cannot be read, so nothing in it can be changed: {error}"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_backup_of_damaged_file_freezes_writes_and_preserves_bytes() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("settings.json");
        let damaged = b"{\"broken\":";
        std::fs::write(&path, damaged).unwrap();
        let (paper, data, loaded) = Paper::open_with::<BTreeMap<String, Value>>(
            path.clone(),
            |_, _| Err(io::Error::other("disk full")),
        );
        assert!(data.is_empty());
        assert!(matches!(loaded, Loaded::Unreadable { .. }));
        assert!(paper.save(br#"{"clean":true}"#).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), damaged);
    }

    #[test]
    fn disk_change_detects_same_length_edit_and_rejects_corrupted_json() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("settings.json");
        std::fs::write(&path, br#"{"a":1}"#).unwrap();
        let (paper, _, _) = Paper::open::<BTreeMap<String, Value>>(path.clone());
        assert!(matches!(
            paper.disk_change::<BTreeMap<String, Value>>(),
            DiskChange::Unchanged
        ));
        std::fs::write(&path, br#"{"a":2}"#).unwrap();
        match paper.disk_change::<BTreeMap<String, Value>>() {
            DiskChange::Changed(map, version) => {
                assert_eq!(map.get("a"), Some(&Value::from(2)));
                paper.record_version(version);
            }
            _ => panic!("expected external change"),
        }
        assert!(matches!(
            paper.disk_change::<BTreeMap<String, Value>>(),
            DiskChange::Unchanged
        ));
        std::fs::write(&path, b"{").unwrap();
        assert!(matches!(
            paper.disk_change::<BTreeMap<String, Value>>(),
            DiskChange::Unreadable(_)
        ));
    }
}
