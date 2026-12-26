use std::sync::{Arc, Mutex, PoisonError};

use app_kernel::{InstallError, Package, Patience, Plugin, Source};

use super::{Doing, Market, Stuck, author, fetch::{NOT_IT, Wanted}, index::{Listing, Release}, kept::Known};
use crate::package::unpack_bytes;

const TOLD_EVERY: u64 = 64 << 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agreed {
    OnlyByItself,
    Pressed,
    AlsoMoved,
}

struct Busy<'a> {
    market: &'a Market,
    id: &'a str,
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.market.now().doing.remove(self.id);
        (self.market.tell)();
    }
}

impl Market {
    pub fn before_first_install(&self, id: &str, on: bool, settings: Vec<(&'static str, bool)>) {
        self.now().previous.insert(id.to_owned(), super::Previous { on, settings });
    }

    fn busy<'a>(&'a self, id: &'a str) -> Result<Busy<'a>, Stuck> {
        let mut now = self.now();
        if now.doing.contains_key(id) {
            return Err(Stuck::Busy);
        }
        now.doing.insert(id.to_owned(), Doing::Waiting);
        drop(now);
        Ok(Busy { market: self, id })
    }

    fn does(&self, id: &str, doing: Doing) {
        if let Some(now) = self.now().doing.get_mut(id) {
            *now = doing;
        }
        (self.tell)();
    }

    fn wanted<'l>(&self, listing: &'l Listing, agreed: Agreed, installed: Option<&Plugin>) -> Result<&'l Release, Stuck> {
        let (_, revoked) = self.index()?;
        let (beta, known) = {
            let now = self.now();
            (now.chosen.beta.contains(&listing.id), now.known.get(&listing.id).cloned())
        };
        let choice = self.choice(listing, &revoked, installed.map(|plugin| plugin.version.as_str()), beta);
        let by_itself = agreed == Agreed::OnlyByItself;
        if by_itself && !matches!(installed.map(|plugin| &plugin.source), Some(Source::Official | Source::Market)) {
            return Err(Stuck::NothingNewer);
        }
        let release = if by_itself { choice.by_itself } else { choice.install.or(choice.update) };
        let release = release.ok_or(Stuck::NothingNewer)?;
        let refused = known.as_ref().and_then(|known| known.refused.as_deref());
        if by_itself && refused == Some(release.version_text()) {
            return Err(Stuck::NothingNewer);
        }
        let pin = known.as_ref().map(|known| &known.pin).filter(|pin| !pin.repository.is_empty());
        match author::moved(listing, release, pin.filter(|_| installed.is_some())) {
            Some(moved) if agreed != Agreed::AlsoMoved => Err(Stuck::Moved(moved)),
            _ => Ok(release),
        }
    }

    pub async fn put(&self, id: &str, patience: Patience, agreed: Agreed) -> Result<String, Stuck> {
        let _busy = self.busy(id)?;
        let done = self.put_in(id, patience, agreed).await;
        let mut now = self.now();
        match &done {
            Err(why) if !matches!(why, Stuck::NothingNewer) => now.stuck.insert(id.to_owned(), why.clone()),
            _ => now.stuck.remove(id),
        };
        drop(now);
        done
    }

    async fn put_in(&self, id: &str, patience: Patience, agreed: Agreed) -> Result<String, Stuck> {
        if self.index().is_err() && agreed != Agreed::OnlyByItself {
            self.refresh().await?;
        }
        let (index, _) = self.index()?;
        let listing = index.get(id).ok_or(Stuck::NothingNewer)?;
        let installed = self.installed(id);
        let release = self.wanted(listing, agreed, installed.as_ref())?;
        if agreed == Agreed::OnlyByItself {
            (self.tell)();
        }
        let bytes = self.download(id, release).await?;
        self.does(id, Doing::Installing);
        let source = if listing.official { Source::Official } else { Source::Market };
        let expected = installed.filter(|_| agreed == Agreed::OnlyByItself);
        let done = self.install(id, release, bytes, source, patience, expected).await;
        if let Err(Stuck::Refused(_) | Stuck::Damaged(_)) = &done {
            self.remember(id, |known| known.refused = Some(release.version_text().to_owned()));
        }
        done?;
        self.remember(id, |known| {
            known.pin = author::pin(listing, release, Some(&known.pin));
            known.refused = None;
        });
        if self.now().revoked.stops(id, release.version_text()).is_none()
            && let Err(error) = self.kernel.no_longer_revoked(id).await
        {
            log::warn!("{id}: {error}");
        }
        Ok(release.version_text().to_owned())
    }

    fn remember(&self, id: &str, change: impl FnOnce(&mut Known)) {
        let mut now = self.now();
        change(now.known.entry(id.to_owned()).or_default());
        if let Err(error) = self.kept.know(&now.known) {
            log::warn!("what the market knows about {id} was not written down: {error}");
        }
    }

    async fn download(&self, id: &str, release: &Release) -> Result<Vec<u8>, Stuck> {
        let Some(me) = self.me.upgrade() else { return Err(Stuck::Busy) };
        let (who, all, last) = (id.to_owned(), release.size, Mutex::new(None::<u64>));
        let told = move |have: u64| {
            let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
            if last.is_none_or(|last| have < last || have - last >= TOLD_EVERY) || have == all {
                *last = Some(have);
                me.does(&who, Doing::Downloading { have, all });
            }
        };
        let wanted = Wanted { url: &release.url, sha256: &release.sha256, size: release.size };
        let came = self.fetcher.package(wanted, &self.kept.downloads(), Arc::new(told)).await;
        came.map_err(|why| if why == NOT_IT { Stuck::NotTrusted(why) } else { Stuck::Offline(why) })
    }

    async fn install(
        &self,
        id: &str,
        release: &Release,
        bytes: Vec<u8>,
        source: Source,
        patience: Patience,
        expected: Option<Plugin>,
    ) -> Result<(), Stuck> {
        let work = move || {
            let folder = tempfile::tempdir().map_err(|error| Stuck::Disk(error.to_string()))?;
            unpack_bytes(&bytes, folder.path(), &[]).map_err(|refused| match refused {
                crate::Refused::Disk(error) => Stuck::Disk(error),
                other => Stuck::Damaged(other.to_string()),
            })?;
            let package = Package::read_for_install(folder.path()).map_err(|error| match error {
                InstallError::Changed => Stuck::NothingNewer,
                InstallError::Failed(why) => Stuck::Disk(why),
                InstallError::Refused(why) => Stuck::Damaged(why),
            })?;
            if !package.runs_here() {
                return Err(Stuck::Refused(format!("{} does not run on this system", package.id)));
            }
            Ok((folder, package))
        };
        let unpacked = tokio::task::spawn_blocking(work).await;
        let (folder, package) = unpacked.map_err(|error| Stuck::Disk(error.to_string()))??;
        if *package.id != *id || package.manifest.version != release.version_text() {
            return Err(Stuck::Damaged(format!(
                "it holds {} {} instead of {id} {}",
                package.id,
                package.manifest.version,
                release.version_text()
            )));
        }
        if package.manifest.runtime != release.runtime {
            return Err(Stuck::Damaged(format!(
                "{id}: 插件类型和目录不符 / runtime mismatch: plugin.toml = {}, index = {}",
                package.manifest.runtime.as_str(),
                release.runtime.as_str()
            )));
        }
        let installed = self.installed(id);
        let first = expected.is_none() && installed.is_none() && source == Source::Official;
        let now = installed.and_then(|plugin| semver::Version::parse(&plugin.version).ok());
        if now.is_some_and(|now| release.version.cmp_precedence(&now).is_le()) {
            return Err(Stuck::NothingNewer);
        }
        let previous = self.now().previous.get(id).cloned().filter(|_| first);
        let off = first && previous.as_ref().map_or_else(|| package.manifest.off_at_first(), |old| !old.on);
        let done = if off {
            self.kernel.install_off(folder.path().to_owned(), true, patience).await.map_err(InstallError::from)
        } else {
            self.kernel.install_checked(folder.path().to_owned(), source, patience, expected).await
        };
        if done.is_ok() && let Some(previous) = previous {
            for (key, value) in previous.settings {
                if let Err(error) = self.kernel.adopt(id, key, value.into()) {
                    log::warn!("{id}: {key} could not be restored: {error}");
                }
            }
        }
        let part = super::fetch::part_of(&self.kept.downloads(), &release.sha256);
        let _ = tokio::task::spawn_blocking(move || {
            let _ = std::fs::remove_file(part);
            drop(folder);
        })
        .await;
        done.map(drop).map_err(|error| match error {
            InstallError::Changed => Stuck::NothingNewer,
            InstallError::Failed(why) => Stuck::Disk(why),
            InstallError::Refused(why) => Stuck::Refused(why),
        })
    }
}
