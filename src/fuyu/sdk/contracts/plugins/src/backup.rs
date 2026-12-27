//! `backup/v1`: the backups the main program keeps of all its data, and how to go back to one.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "backup/v1";

/// Why a backup was made.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Reason {
    /// Before the first start of a new version.
    #[default]
    Update,
    /// Someone asked for it.
    Asked,
    /// Right before another backup was put back.
    BeforeRestore,
    #[serde(other)]
    Unknown,
}

/// One backup of all the data.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Backup {
    /// Its name, which is what `restore` takes.
    pub name: String,
    /// The version of Fuyu that made it.
    pub version: String,
    /// When it was made, in milliseconds since 1970.
    pub made_at: i64,
    /// Why it was made.
    pub reason: Reason,
    /// How many files it holds.
    pub files: u32,
    /// How large those files are together. Backups share equal files, so the disk holds less.
    pub bytes: u64,
    /// Files that could not come along, as paths inside the data folder.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub left_out: Vec<String>,
}

impl Backup {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Backup {
    with_name => name: String,
    with_version => version: String,
    with_made_at => made_at: i64,
    with_reason => reason: Reason,
    with_files => files: u32,
    with_bytes => bytes: u64,
    with_left_out => left_out: Vec<String>,
});

/// Which backup to go back to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Restore {
    /// The name of the backup.
    pub name: String,
}

impl Restore {
    pub const fn new(name: String) -> Self {
        Self { name }
    }
}

service! {
    /// The backups of the main program.
    pub trait Backups as BackupsV1 = "backup/v1" {
        /// Every backup that is whole, the newest first.
        async fn list(()) -> Vec<Backup>, items;
        /// Back everything up now. The oldest backups make room. Fails with `no-room` when the
        /// disk is too full.
        async fn make(()) -> Backup, within 900;
        /// Go back to a backup. Works only when the user just pressed something. The main program
        /// asks the user itself; a yes makes it back up what is there now, close and open again
        /// with the old data. Answers whether the user said yes. Fails with `not-found` when
        /// there is no such backup and `damaged` when it is not whole.
        async fn restore(Restore) -> bool, within 3600;
        /// A backup was made.
        event changed -> ();
    }
}

#[derive(Default)]
struct Held {
    backups: Vec<Backup>,
    refusal: Option<Failure>,
    says_no: bool,
    asked: Vec<String>,
}

/// Backups for plugin tests: it lists what the test put in and remembers what was asked back.
/// It does not check that the user pressed something, as the main program does.
#[derive(Default)]
pub struct FakeBackups(Mutex<Held>);

impl FakeBackups {
    /// What `list` answers from here on, the newest first.
    pub fn set_backups(&self, backups: Vec<Backup>) {
        self.lock().backups = backups;
    }

    /// Make `make` and `restore` fail from here on, or work again with `None`.
    pub fn set_refusal(&self, refusal: Option<Failure>) {
        self.lock().refusal = refusal;
    }

    /// Whether the user answers no when asked about a restore.
    pub fn set_says_no(&self, says_no: bool) {
        self.lock().says_no = says_no;
    }

    /// The names the user agreed to go back to, in order.
    pub fn restored(&self) -> Vec<String> {
        self.lock().asked.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(&self) -> Result<Backup, Failure> {
        let mut held = self.lock();
        if let Some(refusal) = &held.refusal {
            return Err(refusal.clone());
        }
        let at = held.backups.len() + 1;
        let made = Backup {
            name: format!("asked-{at}"),
            reason: Reason::Asked,
            ..Backup::default()
        };
        held.backups.insert(0, made.clone());
        Ok(made)
    }

    fn go_back(&self, name: String) -> Result<bool, Failure> {
        let mut held = self.lock();
        if let Some(refusal) = &held.refusal {
            return Err(refusal.clone());
        }
        if !held.backups.iter().any(|backup| backup.name == name) {
            return Err(Failure::new("not-found", format!("there is no backup {name}")));
        }
        if held.says_no {
            return Ok(false);
        }
        held.asked.push(name);
        Ok(true)
    }
}

impl Backups for FakeBackups {
    fn list(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Backup>, Failure>> {
        let backups = self.lock().backups.clone();
        Box::pin(std::future::ready(Ok(backups)))
    }

    fn make(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Backup, Failure>> {
        Box::pin(std::future::ready(self.add()))
    }

    fn restore(&self, _caller: Caller, request: Restore) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(std::future::ready(self.go_back(request.name)))
    }
}
