use std::{
    fmt,
    path::{Component, Path},
    sync::{Arc, Weak},
};

use fuyu_api::PluginRuntime;
use tokio::sync::mpsc::WeakUnboundedSender;

use super::{SwitchAction, SwitchError, incident::Stamp};
use crate::{
    Kernel, Package, Plugin, Source, Status, Why,
    install::Gate,
    is_version, lock,
    paper::Written,
    roster::Entry,
    shared::{Book, Shared, UnitHandle},
    unit::Msg,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchReason {
    User,
    Paused,
    Faults,
    Revoked,
}

#[derive(Clone)]
pub struct SwitchSnapshot(Arc<Snapshot>);

struct Snapshot {
    installation: Installation,
    off: Option<Why>,
    paused: bool,
    hunted: bool,
    updating: bool,
    runtime_blocked: bool,
    suspended: bool,
    failed: bool,
    incident: Option<Stamp>,
}

struct Installation {
    id: Arc<str>,
    folder: String,
    since: u64,
    version: String,
    runtime: PluginRuntime,
    source: Source,
    package: Option<Weak<Package>>,
    gate: Weak<Gate>,
    channel: Option<WeakUnboundedSender<Msg>>,
}

fn hunted(book: &Book, id: &str) -> bool {
    book.hunting.now().is_some_and(|hunt| hunt.paused.iter().any(|paused| paused == id))
}

fn failed(status: &Status, runtime_blocked: bool) -> bool {
    matches!(status, Status::Broken { .. } | Status::Off { why: Some(Why::Faults { .. }) })
        || (runtime_blocked && matches!(status, Status::Off { why: None }))
}

impl Installation {
    fn capture(book: &Book, id: &Arc<str>, entry: &Entry) -> Self {
        let unit = book.units.get(id);
        Self {
            id: Arc::clone(id),
            folder: entry.folder.clone(),
            since: entry.since,
            version: entry.version.clone(),
            runtime: entry.runtime,
            source: entry.source(),
            package: book.packages.get(id).map(Arc::downgrade),
            gate: unit.map(|unit| Arc::downgrade(&unit.gate)).unwrap_or_default(),
            channel: unit.map(|unit| unit.tx.downgrade()),
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.id == other.id
            && self.gate.ptr_eq(&other.gate)
            && self.folder == other.folder
            && self.since == other.since
            && self.version == other.version
            && self.runtime == other.runtime
            && self.source == other.source
            && match (&self.package, &other.package) {
                (Some(a), Some(b)) => a.ptr_eq(b),
                (None, None) => true,
                _ => false,
            }
            && self
                .channel
                .as_ref()
                .and_then(|tx| tx.upgrade())
                .zip(other.channel.as_ref().and_then(|tx| tx.upgrade()))
                .is_some_and(|(a, b)| a.same_channel(&b))
    }

    fn valid(&self, shared: &Shared, package: Option<&Package>) -> bool {
        !self.folder.is_empty()
            && Path::new(&self.folder).components().all(|part| matches!(part, Component::Normal(_)))
            && is_version(&self.version)
            && package.is_none_or(|package| {
                self.id == package.id
                    && *self.id == package.manifest.id
                    && self.version == package.manifest.version
                    && self.runtime == package.manifest.runtime
                    && shared.packages().join(&self.folder) == package.folder
            })
    }
}

impl Kernel {
    pub fn plugins_with_switches(&self) -> Vec<(Plugin, SwitchSnapshot)> {
        let book = lock(&self.0.book);
        self.plugins_in(&book)
            .into_iter()
            .map(|plugin| {
                let snapshot = SwitchSnapshot::capture(&book, &plugin.id, &plugin.status);
                (plugin, snapshot)
            })
            .collect()
    }
}

impl fmt::Debug for SwitchSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SwitchSnapshot")
            .field("id", &self.id())
            .field("off", &self.off())
            .finish_non_exhaustive()
    }
}

impl PartialEq for SwitchSnapshot {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.same_installation(other)
                && self.0.off == other.0.off
                && self.paused() == other.paused()
                && self.hunted() == other.hunted()
                && self.update_pending() == other.update_pending()
                && self.runtime_blocked() == other.runtime_blocked()
                && self.suspended() == other.suspended()
                && self.0.failed == other.0.failed
                && self.0.incident == other.0.incident)
    }
}

impl SwitchSnapshot {
    pub(super) fn capture(book: &Book, id: &Arc<str>, status: &Status) -> Self {
        let entry = &book.roster.plugins[&**id];
        let runtime_blocked = book.roster.missing_runtime.contains(&**id);
        let suspended = runtime_blocked
            && book.roster.suspended.contains(&**id)
            && matches!(status, Status::Broken { why } if why != Status::NODE_UNAVAILABLE);
        let failed = failed(status, runtime_blocked);
        Self(Arc::new(Snapshot {
            installation: Installation::capture(book, id, entry),
            off: entry.off.clone(),
            paused: book.roster.paused.contains(&**id),
            hunted: hunted(book, id),
            updating: entry.updating.is_some() || matches!(status, Status::Updating),
            runtime_blocked,
            suspended,
            failed,
            incident: book.units.get(id).filter(|_| failed).map(|unit| unit.gate.incident.stamp()),
        }))
    }

    pub(super) fn same_incident(&self, unit: &UnitHandle) -> bool {
        self.0.incident.as_ref().is_some_and(|stamp| stamp.current(unit))
    }

    pub fn id(&self) -> &str {
        &self.0.installation.id
    }

    pub fn same_installation(&self, other: &Self) -> bool {
        self.0.installation.same(&other.0.installation)
    }

    pub fn saved_on(&self) -> bool {
        self.0.off.is_none()
    }

    pub fn off(&self) -> Option<SwitchReason> {
        self.0.off.as_ref().map(|why| match why {
            Why::User => SwitchReason::User,
            Why::Paused => SwitchReason::Paused,
            Why::Faults { .. } => SwitchReason::Faults,
            Why::Revoked { .. } => SwitchReason::Revoked,
        })
    }

    pub fn paused(&self) -> bool {
        self.0.paused
    }

    pub fn hunted(&self) -> bool {
        self.0.hunted
    }

    pub fn update_pending(&self) -> bool {
        self.0.updating
    }

    pub fn runtime_blocked(&self) -> bool {
        self.0.runtime_blocked
    }

    pub fn suspended(&self) -> bool {
        self.0.suspended
    }

    pub fn can_retry(&self) -> bool {
        self.needed(SwitchAction::Retry) == Ok(true)
    }

    fn original_unit<'a>(&self, book: &'a Book) -> Result<(&'a Entry, &'a UnitHandle), SwitchError> {
        let original = &self.0.installation;
        let id = self.id();
        let Some(entry) = book.roster.plugins.get(id) else {
            return Err(if book.roster.skipped().iter().any(|key| key == id) {
                SwitchError::Unavailable
            } else {
                SwitchError::NotInstalled
            });
        };
        let unit = book.units.get(id).ok_or(SwitchError::Unavailable)?;
        if self.update_pending() || entry.updating.is_some() {
            return Err(SwitchError::Busy);
        }
        if original.channel.is_none() || unit.tx.is_closed() {
            return Err(SwitchError::Unavailable);
        }
        if !original.same(&Installation::capture(book, &original.id, entry)) {
            return Err(SwitchError::Conflict);
        }
        Ok((entry, unit))
    }

    pub(crate) fn uninstall_target(&self, shared: &Shared) -> Result<UnitHandle, SwitchError> {
        let book = lock(&shared.book);
        let (entry, unit) = self.original_unit(&book)?;
        let id = self.id();
        let unconfirmed = self.0.installation.package.is_none()
            && !self.0.failed && self.saved_on() && !self.paused();
        if shared.closing.load(std::sync::atomic::Ordering::SeqCst)
            || unconfirmed
            || !crate::is_plugin_id(id)
            || !crate::supports_runtime(entry.runtime)
            || !self.0.installation.valid(shared, book.packages.get(id).map(AsRef::as_ref))
        {
            return Err(SwitchError::Unavailable);
        }
        self.check_package_status(&lock(&unit.status))?;
        Ok(unit.clone())
    }

    pub(super) fn target(&self, shared: &Shared, book: &Book) -> Result<UnitHandle, SwitchError> {
        let (entry, unit) = self.original_unit(book)?;
        let id = self.id();
        if self.0.off != entry.off
            || self.paused() != book.roster.paused.contains(id)
            || self.hunted() != hunted(book, id)
        {
            return Err(SwitchError::Conflict);
        }
        if !self.0.installation.valid(shared, book.packages.get(id).map(AsRef::as_ref)) {
            return Err(SwitchError::Unavailable);
        }
        Ok(unit.clone())
    }

    fn check_package_status(&self, status: &Status) -> Result<(), SwitchError> {
        if matches!(status, Status::Updating) {
            return Err(SwitchError::Busy);
        }
        if self.0.installation.package.is_none()
            && !matches!(status, Status::Broken { .. } | Status::Off { why: Some(_) })
        {
            return Err(SwitchError::Unavailable);
        }
        Ok(())
    }

    pub(super) fn check_status(
        &self,
        book: &Book,
        status: &Status,
        action: SwitchAction,
    ) -> Result<(), SwitchError> {
        self.check_package_status(status)?;
        if action == SwitchAction::Retry
            && (self.runtime_blocked() != book.roster.missing_runtime.contains(self.id())
                || self.suspended() != book.roster.suspended.contains(self.id())
                || self.0.failed != failed(status, self.runtime_blocked())
                || (self.0.failed && !self.same_incident(&book.units[self.id()])))
        {
            return Err(SwitchError::Conflict);
        }
        Ok(())
    }

    pub(super) fn needed(&self, action: SwitchAction) -> Result<bool, SwitchError> {
        if self.update_pending() || self.0.installation.channel.is_none() {
            return Err(SwitchError::Unavailable);
        }
        if self.off() == Some(SwitchReason::Revoked) {
            return Err(SwitchError::Revoked);
        }
        match action {
            SwitchAction::Disable => Ok(self.off() != Some(SwitchReason::User)),
            _ if self.hunted() => Err(SwitchError::Paused),
            SwitchAction::Enable => Ok(!self.saved_on() || self.paused()),
            SwitchAction::Retry => match self.off() {
                Some(SwitchReason::User) => Err(SwitchError::UserDisabled),
                Some(SwitchReason::Paused) => Err(SwitchError::Paused),
                _ if self.paused() => Err(SwitchError::Paused),
                _ => Ok(self.0.failed),
            },
        }
    }

    pub(super) async fn reread(&self, shared: &Shared) -> Result<Option<Arc<Package>>, SwitchError> {
        let original = &self.0.installation;
        if original.package.is_some() {
            return Ok(None);
        }
        let folder = shared.packages().join(&original.folder);
        let id = Arc::clone(&original.id);
        let runtime = original.runtime;
        let read = tokio::task::spawn_blocking(move || Package::installed(&folder, &id, runtime));
        let package = tokio::time::timeout(shared.limits.ask, read)
            .await
            .map_err(|_| SwitchError::Busy)?
            .map_err(|_| SwitchError::Unavailable)?
            .map_err(|_| SwitchError::ReadFailed)?;
        if !original.valid(shared, Some(&package)) {
            return Err(SwitchError::Conflict);
        }
        Ok(Some(Arc::new(package)))
    }
}
