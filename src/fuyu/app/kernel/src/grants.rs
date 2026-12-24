use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Arc, Weak},
};

use fuyu_api::{Manifest, Point};
use serde::{Deserialize, Serialize};

use crate::{
    kernel::Kernel,
    lock,
    news::News,
    package::rooted,
    shared::Shared,
    unit::{Msg, Status},
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Allowed {
    pub hosts: BTreeSet<String>,
    pub local_network: bool,
    pub folders: BTreeSet<String>,
    pub databases: BTreeSet<String>,
    pub open_schemes: BTreeSet<String>,
}

type Mix = fn(&BTreeSet<String>, &BTreeSet<String>) -> BTreeSet<String>;

impl Allowed {
    pub fn asked_by(manifest: &Manifest) -> Self {
        let set = |all: &[String]| all.iter().cloned().collect();
        Self {
            hosts: set(&manifest.hosts),
            local_network: manifest.local_network,
            folders: set(&manifest.folders),
            databases: set(&manifest.databases),
            open_schemes: set(&manifest.open_schemes),
        }
    }

    pub fn is_nothing(&self) -> bool {
        *self == Self::default()
    }

    fn mix(&self, other: &Self, local_network: bool, mix: Mix) -> Self {
        Self {
            hosts: mix(&self.hosts, &other.hosts),
            local_network,
            folders: mix(&self.folders, &other.folders),
            databases: mix(&self.databases, &other.databases),
            open_schemes: mix(&self.open_schemes, &other.open_schemes),
        }
    }

    pub fn common(&self, other: &Self) -> Self {
        let both = self.local_network && other.local_network;
        self.mix(other, both, |one, two| one & two)
    }

    pub fn with(&self, other: &Self) -> Self {
        let either = self.local_network || other.local_network;
        self.mix(other, either, |one, two| one | two)
    }

    pub fn without(&self, other: &Self) -> Self {
        let left = self.local_network && !other.local_network;
        self.mix(other, left, |one, two| one - two)
    }
}

#[derive(Clone)]
pub struct Grants(Weak<Shared>);

impl Grants {
    fn of(&self, plugin: &str) -> Allowed {
        self.0
            .upgrade()
            .map(|shared| shared.allowed(plugin))
            .unwrap_or_default()
    }

    pub fn hosts(&self, plugin: &str) -> Vec<String> {
        self.of(plugin).hosts.into_iter().collect()
    }

    pub fn local_network(&self, plugin: &str) -> bool {
        self.of(plugin).local_network
    }

    pub fn own_ports(&self) -> Vec<u16> {
        self.0
            .upgrade()
            .map(|shared| lock(&shared.ports).iter().copied().collect())
            .unwrap_or_default()
    }

    pub fn databases(&self, plugin: &str) -> Vec<PathBuf> {
        paths(&self.of(plugin).databases)
    }

    pub fn settings_shown(&self, plugin: &str) -> bool {
        self.0.upgrade().is_some_and(|shared| {
            let shown = lock(&shared.shown);
            let mut own = shown.iter().filter(|(owner, _)| **owner == *plugin);
            own.any(|(_, surface)| surface.point == Point::Settings)
        })
    }

    pub fn open_schemes(&self, plugin: &str) -> Vec<String> {
        self.of(plugin).open_schemes.into_iter().collect()
    }
}

fn paths(written: &BTreeSet<String>) -> Vec<PathBuf> {
    written.iter().filter_map(|path| rooted(path)).collect()
}

impl Shared {
    pub fn allowed(&self, plugin: &str) -> Allowed {
        let book = lock(&self.book);
        let (Some(entry), Some(package)) =
            (book.roster.plugins.get(plugin), book.packages.get(plugin))
        else {
            return Allowed::default();
        };
        entry.allowed.common(&Allowed::asked_by(&package.manifest))
    }

    pub fn folders_for(&self, plugin: &str, manifest: &Manifest) -> Vec<PathBuf> {
        let book = lock(&self.book);
        let entry = book.roster.plugins.get(plugin);
        let asked = Allowed::asked_by(manifest);
        entry.map_or_else(Vec::new, |entry| {
            paths(&entry.allowed.common(&asked).folders)
        })
    }

    async fn change_allowed(
        &self,
        id: &Arc<str>,
        change: impl FnOnce(&Allowed, &Allowed) -> Allowed,
    ) -> Result<(), String> {
        let unit = self.unit(id).ok_or("Fuyu is closing")?;
        let _one_at_a_time = unit.gate.lock_owned().await;
        let (before, after) = {
            let mut book = lock(&self.book);
            let (Some(entry), Some(package)) =
                (book.roster.plugins.get(&**id), book.packages.get(id))
            else {
                return Err(format!("{id} is not installed"));
            };
            let asked = Allowed::asked_by(&package.manifest);
            let after = change(&entry.allowed, &asked);
            let before = entry.allowed.common(&asked);
            let written = book.roster.change(|roster| {
                if let Some(entry) = roster.plugins.get_mut(&**id) {
                    entry.allowed.clone_from(&after);
                }
            });
            written.map_err(|error| error.to_string())?;
            (before, after.common(&asked))
        };
        let taken = !before.without(&after).is_nothing();
        let up = matches!(
            self.status(id),
            Some(Status::Starting | Status::Running | Status::Waiting { .. })
        );
        if up && (taken || before.folders != after.folders) {
            self.ask_unit(id, |done| Msg::Off { why: None, done })
                .await?;
            self.wake(id);
        }
        self.tell(News::Plugins);
        Ok(())
    }
}

impl Kernel {
    pub fn grants(&self) -> Grants {
        Grants(Arc::downgrade(&self.0))
    }

    pub fn keeps_port(&self, port: u16) {
        lock(&self.0.ports).insert(port);
    }

    pub async fn allow(&self, plugin: &str, more: Allowed) -> Result<(), String> {
        let id: Arc<str> = plugin.into();
        self.steadily(move |shared| async move {
            let add = |now: &Allowed, asked: &Allowed| now.with(&more.common(asked));
            shared.change_allowed(&id, add).await
        })
        .await
    }

    pub async fn forbid(&self, plugin: &str, less: Allowed) -> Result<(), String> {
        let id: Arc<str> = plugin.into();
        self.steadily(move |shared| async move {
            let take = |now: &Allowed, _: &Allowed| now.without(&less);
            shared.change_allowed(&id, take).await
        })
        .await
    }
}
