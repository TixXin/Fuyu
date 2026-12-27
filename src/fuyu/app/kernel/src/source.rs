use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use crate::{
    install::Patience,
    kernel::{Kernel, Plugin},
    lock,
    roster::{Entry, Why},
    shared::Shared,
};

const OURS: &str = "@fuyu/";

#[derive(Debug)]
pub enum InstallError {
    Changed,
    Failed(String),
    Refused(String),
}

impl From<String> for InstallError {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}

impl InstallError {
    pub(crate) fn message(self) -> String {
        match self {
            Self::Changed => "the original installation changed".into(),
            Self::Failed(why) | Self::Refused(why) => why,
        }
    }

    pub(crate) fn rolled_back(self) -> Self {
        let explain = |why: String| format!("the new version did not work, so the old one is back: {why}");
        match self {
            Self::Changed => Self::Changed,
            Self::Failed(why) => Self::Failed(explain(why)),
            Self::Refused(why) => Self::Refused(explain(why)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Official,
    Market,
    Developer(String),
    File,
}

pub(crate) struct Origin {
    pub source: Source,
    pub market_digest: Option<String>,
}

impl Source {
    pub fn developer(folder: &Path) -> Self {
        Self::Developer(folder.display().to_string())
    }

    pub fn may_bring(&self, id: &str) -> Result<(), String> {
        if matches!(self, Self::File | Self::Market) && id.starts_with(OURS) {
            return Err(format!(
                "names that begin with {OURS} are only for official plugins, and this package is not known to be one"
            ));
        }
        Ok(())
    }

    fn vouches_for(&self, other: &Self) -> bool {
        *self != Self::File && self == other
    }
}

impl Shared {
    pub(crate) async fn origin(&self, source: Source, package: &crate::Package, from_market: bool) -> Origin {
        let verify = self.verify_market.get().filter(|_| from_market && source == Source::Official);
        let market_digest = if let Some(verify) = verify.cloned() {
            let staged = package.clone();
            tokio::task::spawn_blocking(move || verify(&staged)).await.ok().flatten()
        } else {
            None
        };
        Origin { source, market_digest }
    }

    pub(crate) async fn update_guard(
        &self,
        expected: Option<&Plugin>,
    ) -> Result<Option<tokio::sync::OwnedMutexGuard<()>>, InstallError> {
        let Some(was) = expected else { return Ok(None) };
        let unit = lock(&self.book).units.get(&was.id).cloned().ok_or(InstallError::Changed)?;
        let held = unit.gate.lock_owned().await;
        self.installed_for(&was.id, expected)?;
        Ok(Some(held))
    }

    pub(crate) fn installed_for(&self, id: &str, expected: Option<&Plugin>) -> Result<bool, InstallError> {
        let book = lock(&self.book);
        let entry = book.roster.plugins.get(id);
        if let Some(was) = expected
            && !entry.is_some_and(|now| {
                &*was.id == id
                    && was.folder == self.packages().join(&now.folder)
                    && was.since == now.since
                    && was.version == now.version
                    && was.source == now.source()
            })
        {
            return Err(InstallError::Changed);
        }
        Ok(entry.is_some())
    }

    pub fn is_elsewhere(&self, id: &str, source: Option<&Source>) -> bool {
        let book = lock(&self.book);
        let now = book.roster.plugins.get(id).map(Entry::source);
        !source
            .zip(now)
            .is_some_and(|(new, now)| new.vouches_for(&now))
    }
}

impl Entry {
    pub fn source(&self) -> Source {
        match &self.developer {
            Some(folder) => Source::Developer(folder.clone()),
            None if self.official => Source::Official,
            None if self.market => Source::Market,
            None => Source::File,
        }
    }

    pub fn comes_from(&mut self, now: Option<Source>) -> bool {
        let Some(now) = now else { return false };
        let same = now.vouches_for(&self.source());
        self.official = now == Source::Official;
        self.market = now == Source::Market;
        self.developer = match now {
            Source::Developer(folder) => Some(folder),
            Source::Official | Source::Market | Source::File => None,
        };
        same
    }
}

impl Kernel {
    pub async fn install(
        &self,
        folder: PathBuf,
        official: bool,
        patience: Patience,
    ) -> Result<Arc<str>, String> {
        let source = if official { Source::Official } else { Source::File };
        self.install_from(folder, source, patience).await
    }

    pub async fn install_from(&self, folder: PathBuf, source: Source, patience: Patience) -> Result<Arc<str>, String> {
        self.install_local(folder, source, patience, false).await
    }

    pub async fn install_local(
        &self,
        folder: PathBuf,
        source: Source,
        patience: Patience,
        off: bool,
    ) -> Result<Arc<str>, String> {
        self.steadily(move |shared| async move {
            shared.install(folder, source, patience, off.then_some(Why::User), None, false)
                .await.map_err(InstallError::message)
        }).await
    }

    pub async fn install_checked(
        &self,
        folder: PathBuf,
        source: Source,
        patience: Patience,
        expected: Option<Plugin>,
    ) -> Result<Arc<str>, InstallError> {
        self.steadily(move |shared| async move {
            Ok(shared.install(folder, source, patience, None, expected, true).await)
        })
        .await?
    }

    pub async fn install_off(
        &self,
        folder: PathBuf,
        official: bool,
        patience: Patience,
    ) -> Result<Arc<str>, String> {
        let source = if official { Source::Official } else { Source::File };
        self.steadily(move |shared| async move {
            shared.install(folder, source, patience, Some(Why::User), None, true).await.map_err(InstallError::message)
        })
        .await
    }

    pub async fn develop(&self, folder: PathBuf) -> Result<Arc<str>, String> {
        let source = Source::developer(&folder);
        self.install_from(folder, source, Patience::User).await
    }
}
