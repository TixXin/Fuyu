use std::sync::{Arc, Weak};

use app_kernel::{Kernel, Listening, Service, ServicePhase};
use fuyu_api::{Caller, Failure};
use fuyu_contracts_plugins::backup::{BackupsV1, Restore, SERVICE};
use tokio::sync::watch;

pub use fuyu_contracts_plugins::backup::{Backup, Reason};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    KernelNotReady,
    ServiceUnavailable,
    Busy,
    Missing,
    Changed,
    NoRoom,
    Damaged,
    UnknownOutcome,
    Failed,
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        match failure.code.as_str() {
            Failure::NOT_READY | Failure::NO_METHOD | Failure::UNSUPPORTED => Self::ServiceUnavailable,
            "busy" => Self::Busy,
            Failure::NOT_FOUND => Self::Missing,
            "no-room" => Self::NoRoom,
            "damaged" => Self::Damaged,
            Failure::TIMEOUT | Failure::PEER_GONE => Self::UnknownOutcome,
            _ => Self::Failed,
        }
    }
}

#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreReceipt {
    Cancelled,
    RestartScheduled,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    kernel: Weak<Kernel>,
    entries: Arc<[Backup]>,
}

impl Snapshot {
    pub fn entries(&self) -> &[Backup] {
        &self.entries
    }
}

fn selected<'a>(entries: &'a [Backup], name: &str) -> Result<&'a Backup, Error> {
    if name.trim().is_empty() {
        return Err(Error::Missing);
    }
    let mut matches = entries.iter().filter(|entry| entry.name == name);
    let entry = matches.next().ok_or(Error::Missing)?;
    if matches.next().is_some() {
        return Err(Error::Changed);
    }
    Ok(entry)
}

#[must_use]
pub struct Changes {
    _listening: Listening,
    changes: watch::Receiver<()>,
}

impl Changes {
    pub async fn changed(&mut self) -> Result<(), Error> {
        self.changes.changed().await.map_err(|_| Error::ServiceUnavailable)
    }
}

#[derive(Clone)]
pub struct Backups {
    kernel: Option<Arc<Kernel>>,
}

fn provided_by_fuyu(service: &Service) -> bool {
    service.name == SERVICE
        && service.provider.as_deref() == Some("fuyu")
        && service.phase == ServicePhase::Ready
}

impl Backups {
    pub(crate) fn new(kernel: Option<Arc<Kernel>>) -> Self {
        Self { kernel }
    }

    fn host(&self) -> Result<&Arc<Kernel>, Error> {
        let kernel = self.kernel.as_ref().ok_or(Error::KernelNotReady)?;
        let services = kernel.resolve_services(&[SERVICE.to_owned()]);
        if !services.first().is_some_and(provided_by_fuyu) {
            return Err(Error::ServiceUnavailable);
        }
        Ok(kernel)
    }

    pub fn availability(&self) -> Result<(), Error> {
        self.host().map(|_| ())
    }

    pub fn watch(&self) -> Result<Changes, Error> {
        let (send, changes) = watch::channel(());
        let listening = self.host()?.listen(BackupsV1::changed(), &(), move |()| {
            let _ = send.send(());
        })?;
        Ok(Changes { _listening: listening, changes })
    }

    pub async fn list(&self) -> Result<Snapshot, Error> {
        let kernel = self.host()?;
        let entries = kernel.service::<BackupsV1>().list(Caller::new(), ()).await?;
        Ok(Snapshot { kernel: Arc::downgrade(kernel), entries: entries.into() })
    }

    pub async fn make(&self) -> Result<Backup, Error> {
        let service = self.host()?.service::<BackupsV1>();
        service.make(Caller::new(), ()).await.map_err(Error::from)
    }

    pub async fn request_restore(&self, shown: &Snapshot, name: &str) -> Result<RestoreReceipt, Error> {
        let kernel = self.host()?;
        if !shown.kernel.ptr_eq(&Arc::downgrade(kernel)) {
            return Err(Error::Changed);
        }
        let before = selected(shown.entries(), name)?;
        let service = kernel.service::<BackupsV1>();
        let latest = service.list(Caller::new(), ()).await?;
        if selected(&latest, name)? != before {
            return Err(Error::Changed);
        }
        let user = Caller::new().with_by_user(true);
        let request = Restore::new(before.name.clone());
        Ok(if service.restore(user, request).await? {
            RestoreReceipt::RestartScheduled
        } else {
            RestoreReceipt::Cancelled
        })
    }
}

#[cfg(test)]
mod tests;
