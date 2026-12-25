use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

use serde_json::Value;

use crate::files;

const BEFORE: &str = "before-";
const MOST_BEFORE: usize = 3;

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
        let before = || files::read(&last(&path)).ok().flatten();
        let remembered = || before().and_then(|bytes| T::parse(&bytes));
        let mut frozen = false;
        let (written, loaded) = match files::read(&path) {
            Ok(None) => match remembered() {
                Some(written) => {
                    let broken = "missing".into();
                    (written, Loaded::Remembered { broken })
                }
                None => (T::default(), Loaded::Fresh),
            },
            Ok(Some(bytes)) => match T::parse(&bytes) {
                Some(written) => match written.skipped() {
                    skipped if skipped.is_empty() => {
                        remember(&path, &bytes);
                        (written, Loaded::Whole)
                    }
                    skipped => (written, Loaded::Partly { skipped }),
                },
                None => {
                    let aside = path.with_extension(format!("broken-{}.json", files::now_ms()));
                    let _ = files::write(&aside, &bytes);
                    let broken = aside.display().to_string();
                    (
                        remembered().unwrap_or_default(),
                        Loaded::Remembered { broken },
                    )
                }
            },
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
        };
        (paper, written, loaded)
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
