use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use crate::{
    install::Patience,
    kernel::Kernel,
    lock,
    roster::{Entry, Why},
    shared::Shared,
};

const OURS: &str = "@fuyu/";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Official,
    Market,
    Developer(String),
    File,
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
        self.steadily(move |shared| async move { shared.install(folder, source, patience, None).await })
            .await
    }

    pub async fn install_from(&self, folder: PathBuf, source: Source, patience: Patience) -> Result<Arc<str>, String> {
        self.steadily(move |shared| async move { shared.install(folder, source, patience, None).await })
            .await
    }

    pub async fn install_off(
        &self,
        folder: PathBuf,
        official: bool,
        patience: Patience,
    ) -> Result<Arc<str>, String> {
        let source = if official { Source::Official } else { Source::File };
        self.steadily(move |shared| async move { shared.install(folder, source, patience, Some(Why::User)).await })
            .await
    }

    pub async fn develop(&self, folder: PathBuf) -> Result<Arc<str>, String> {
        let source = Source::developer(&folder);
        self.steadily(move |shared| async move { shared.install(folder, source, Patience::User, None).await })
            .await
    }
}
