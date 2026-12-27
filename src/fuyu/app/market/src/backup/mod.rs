pub(crate) mod files;
mod live;
pub(crate) mod names;
mod package;
mod restore;
pub(crate) mod scan;
pub(crate) mod store;

use std::{
    fmt, io,
    path::{Path, PathBuf},
};

use app_system_base::clock::wall_ms;
use serde::{Deserialize, Serialize};

use store::Manifest;

pub use live::copy_live;
pub use names::{FOLDER, is_backup, is_ours as takes, is_ours_there};

const SEEN: &str = "seen.json";
const MOST_TRIES: u32 = 2;

pub type CopyDatabase<'a> = &'a dyn Fn(&Path, &Path) -> io::Result<()>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    Update,
    Asked,
    BeforeRestore,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backup {
    pub name: String,
    pub version: String,
    pub made_ms: i64,
    pub reason: Reason,
    pub files: usize,
    pub bytes: u64,
    pub left_out: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    NoRoom { short: u64 },
    Damaged(String),
    Refused(String),
    Missing,
    Failed(String),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Stuck(pub String);

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Opening {
    pub restored: Option<Result<String, Trouble>>,
    pub made: Option<Result<String, Trouble>>,
}

#[derive(Default, Serialize, Deserialize)]
struct Seen {
    version: String,
    #[serde(default)]
    failed: u32,
    #[serde(default)]
    failed_for: String,
}

pub struct Backups<'a> {
    data: &'a Path,
    root: PathBuf,
    room: &'a dyn Fn(&Path) -> io::Result<u64>,
    now_ms: i64,
    beat: &'a dyn Fn(&'static str),
}

impl fmt::Display for Trouble {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRoom { short } => write!(to, "the disk is {short} bytes short"),
            Self::Damaged(what) => write!(to, "the backup is damaged: {what}"),
            Self::Refused(what) => write!(to, "the backup is refused: {what}"),
            Self::Missing => write!(to, "there is no such backup"),
            Self::Failed(why) => write!(to, "{why}"),
        }
    }
}

impl From<io::Error> for Trouble {
    fn from(error: io::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

fn at(path: &Path) -> impl FnOnce(io::Error) -> Trouble + '_ {
    move |error| Trouble::Failed(format!("{}: {error}", path.display()))
}

impl<'a> Backups<'a> {
    pub fn new(data: &'a Path, room: &'a dyn Fn(&Path) -> io::Result<u64>) -> Self {
        Self {
            data,
            root: data.join(FOLDER),
            room,
            now_ms: wall_ms(),
            beat: &|_| {},
        }
    }

    pub fn make(
        &self,
        version: &str,
        reason: Reason,
        copy: Option<CopyDatabase<'_>>,
    ) -> Result<String, Trouble> {
        self.make_keeping(version, reason, copy, None)
    }

    pub(crate) fn verify_backup(&self, name: &str) -> Result<(), Trouble> {
        self.verify(&self.manifest(name)?)
    }

    pub fn list(&self) -> Vec<Backup> {
        let names = self.names().unwrap_or_default();
        names
            .into_iter()
            .rev()
            .filter_map(|name| {
                let manifest = self.manifest(&name).ok()?;
                let bytes = Self::total(&manifest);
                Some(Backup {
                    name,
                    version: manifest.version,
                    made_ms: manifest.made_ms,
                    reason: manifest.reason,
                    files: manifest.files.len(),
                    bytes,
                    left_out: manifest.left_out,
                })
            })
            .collect()
    }

    pub fn before_opening(&self, version: &str) -> Result<Opening, Stuck> {
        let mut opening = Opening {
            restored: self.finish_what_was_begun()?,
            made: None,
        };
        if opening.restored.is_none() {
            opening.restored = self.restore_if_asked(version)?;
        }
        if matches!(opening.restored, Some(Ok(_))) {
            self.note_seen(version, 0);
            return Ok(opening);
        }
        opening.made = self.back_up_if_new(version);
        Ok(opening)
    }

    fn back_up_if_new(&self, version: &str) -> Option<Result<String, Trouble>> {
        let seen: Option<Seen> = files::read(&self.root.join(SEEN)).unwrap_or_default();
        let seen = seen.unwrap_or_default();
        if seen.version == version {
            return None;
        }
        let nothing_yet = scan::scan(self.data).is_ok_and(|scene| scene.files.is_empty());
        if nothing_yet {
            self.note_seen(version, 0);
            return None;
        }
        let made = self.make(version, Reason::Update, None);
        let failed = match &made {
            Ok(_) => 0,
            Err(_) if seen.failed_for == version => seen.failed + 1,
            Err(_) => 1,
        };
        self.note_seen(version, failed);
        Some(made)
    }

    fn note_seen(&self, version: &str, failed: u32) {
        let path = self.root.join(SEEN);
        let before: Option<Seen> = files::read(&path).unwrap_or_default();
        let is_over = failed == 0 || failed >= MOST_TRIES;
        let seen = Seen {
            version: if is_over {
                version.to_owned()
            } else {
                before.unwrap_or_default().version
            },
            failed,
            failed_for: version.to_owned(),
        };
        let _ = files::folder(&self.root).and_then(|()| files::write(&path, &seen));
    }

    fn total(manifest: &Manifest) -> u64 {
        manifest.files.iter().map(|file| file.size).sum()
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::link;
