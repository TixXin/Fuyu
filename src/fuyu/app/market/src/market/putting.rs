use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError, atomic::{AtomicBool, Ordering}},
    time::Duration,
};

use app_kernel::{InstallError, Package, Patience, Plugin, Source};
use fuyu_api::PluginRuntime;

use super::{BatchItem, BatchMode, Doing, Market, Stuck, author, fetch::Wanted, index::{Listing, Release}, kept::Known};
use crate::package::unpack_bytes;

const TOLD_EVERY: u64 = 64 << 10;

async fn while_wanted<T>(
    stop: Option<&AtomicBool>,
    work: impl Future<Output = Result<T, Stuck>>,
) -> Result<T, Stuck> {
    let Some(stop) = stop else { return work.await };
    let cancelled = async {
        while !stop.load(Ordering::Acquire) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    tokio::select! {
        biased;
        () = cancelled => Err(Stuck::NothingNewer),
        done = work => done,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agreed {
    OnlyByItself,
    Pressed,
    AlsoMoved,
}

#[derive(Debug)]
pub(super) enum PutError {
    Stuck(Stuck),
    NeedsConfirmation,
}

impl From<Stuck> for PutError {
    fn from(why: Stuck) -> Self {
        Self::Stuck(why)
    }
}

pub(super) struct Busy<'a> {
    market: &'a Market,
    id: &'a str,
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        let mut now = self.market.now();
        now.doing.remove(self.id);
        now.using_node.remove(self.id);
        now.retrying.remove(self.id);
        drop(now);
        (self.market.tell)();
    }
}

impl Market {
    pub fn before_first_install(&self, id: &str, on: bool, settings: Vec<(&'static str, bool)>) {
        self.now().previous.insert(id.to_owned(), super::Previous { on, settings });
    }

    pub(super) fn busy<'a>(&'a self, id: &'a str) -> Result<Busy<'a>, Stuck> {
        let mut now = self.now();
        if now.doing.contains_key(id) {
            return Err(Stuck::Busy);
        }
        if now.stuck.remove(id).is_some() {
            now.retrying.insert(id.to_owned());
        }
        now.node_failures.remove(id);
        now.doing.insert(id.to_owned(), Doing::Waiting);
        drop(now);
        (self.tell)();
        Ok(Busy { market: self, id })
    }

    pub(super) fn does(&self, id: &str, doing: Doing) {
        if let Some(now) = self.now().doing.get_mut(id) {
            *now = doing;
        }
        (self.tell)();
    }

    fn wanted<'l>(
        &self,
        listing: &'l Listing,
        agreed: Agreed,
        installed: Option<&Plugin>,
        expected: Option<PluginRuntime>,
    ) -> Result<&'l Release, PutError> {
        let (_, revoked) = self.index()?;
        let (beta, known) = {
            let now = self.now();
            (now.chosen.beta.contains(&listing.id), now.known.get(&listing.id).cloned())
        };
        let choice = self.choice(listing, &revoked, installed, beta);
        let by_itself = agreed == Agreed::OnlyByItself;
        if by_itself && !matches!(installed.map(|plugin| &plugin.source), Some(Source::Official | Source::Market)) {
            return Err(Stuck::NothingNewer.into());
        }
        let release = if by_itself { choice.by_itself } else { choice.install.or(choice.update) };
        let release = release.ok_or(Stuck::NothingNewer)?;
        if expected.is_some_and(|runtime| release.runtime != runtime) {
            return Err(PutError::NeedsConfirmation);
        }
        let refused = known.as_ref().and_then(|known| known.refused.as_deref());
        if by_itself && refused == Some(release.version_text()) {
            return Err(Stuck::NothingNewer.into());
        }
        let pin = known.as_ref().map(|known| &known.pin).filter(|pin| !pin.repository.is_empty());
        match author::moved(listing, release, pin.filter(|_| installed.is_some())) {
            Some(moved) if agreed != Agreed::AlsoMoved => Err(Stuck::Moved(moved).into()),
            _ => Ok(release),
        }
    }

    pub async fn put(&self, id: &str, patience: Patience, agreed: Agreed) -> Result<String, Stuck> {
        self.put_one(id, patience, agreed, None, None).await.map_err(|why| match why {
            PutError::Stuck(why) => why,
            PutError::NeedsConfirmation => Stuck::NothingNewer,
        })
    }

    pub(super) async fn put_one(
        &self,
        id: &str,
        patience: Patience,
        agreed: Agreed,
        batch: Option<(&BatchItem, &AtomicBool)>,
        expected: Option<PluginRuntime>,
    ) -> Result<String, PutError> {
        let _busy = self.busy(id)?;
        let done = self.put_in(id, patience, agreed, batch, expected).await;
        match &done {
            Err(PutError::Stuck(why)) => self.report(id, why),
            Err(PutError::NeedsConfirmation) => {
                self.now().node_failures.remove(id);
            }
            Ok(_) => {}
        }
        done
    }

    pub(super) fn report(&self, id: &str, why: &Stuck) {
        if !matches!(why, Stuck::NothingNewer | Stuck::Busy) {
            self.now().stuck.insert(id.to_owned(), why.clone());
        }
    }

    fn allows_local(&self, id: &str, version: &str) -> Result<(), Stuck> {
        let revoked = Arc::clone(&self.now().revoked);
        if let Some(entry) = revoked.stops(id, version) {
            return Err(Stuck::Withdrawn(entry.reason.get(&(self.locale)()).to_owned()));
        }
        if revoked.others_need_more_than(&self.version) {
            let zh = (self.locale)().starts_with("zh");
            let detail = if zh { "先更新浮屿，才能再用别人做的插件" } else { "Update Fuyu to use plugins from others again" };
            return Err(Stuck::Withdrawn(detail.into()));
        }
        Ok(())
    }

    pub(super) fn allows_installed(&self, plugin: &Plugin) -> bool {
        !matches!(plugin.status, app_kernel::Status::Off { why: Some(app_kernel::Why::Revoked { .. }) })
            && self.now().revoked.stops(&plugin.id, &plugin.version).is_none()
            && (plugin.source == Source::Official || !self.now().revoked.others_need_more_than(&self.version))
    }

    async fn put_in(
        &self,
        id: &str,
        patience: Patience,
        agreed: Agreed,
        batch: Option<(&BatchItem, &AtomicBool)>,
        expected: Option<PluginRuntime>,
    ) -> Result<String, PutError> {
        let stop = batch.map(|(_, stop)| stop);
        let stopped = || stop.is_some_and(|stop| stop.load(Ordering::Acquire));
        if self.index().is_err() && agreed != Agreed::OnlyByItself {
            while_wanted(stop, self.refresh()).await?;
        }
        let (index, _) = self.index()?;
        let listing = index.get(id).ok_or(Stuck::NothingNewer)?;
        let installed = self.installed(id);
        if let Some((item, _)) = batch
            && (stopped() || item.official_only && !listing.official
                || item.mode != BatchMode::Stage && (installed.is_some() || self.was_installed(id)))
        {
            return Err(Stuck::NothingNewer.into());
        }
        let release = match self.wanted(listing, agreed, installed.as_ref(), expected) {
            Ok(release) => release,
            Err(PutError::Stuck(Stuck::NothingNewer))
                if !stopped()
                    && batch.is_none()
                    && agreed != Agreed::OnlyByItself
                    && let Some(plugin) = installed.as_ref().filter(|plugin| plugin.runtime == PluginRuntime::Node)
                    && expected.is_none_or(|runtime| runtime == PluginRuntime::Node)
                    && self.node_program().is_none()
                    && self.allows_installed(plugin) =>
            {
                while_wanted(stop, self.prepare_node(id)).await?;
                self.wake_node_plugins().await;
                return Ok(plugin.version.clone());
            }
            Err(why) => return Err(why),
        };
        let recheck = || -> Result<(), PutError> {
            if stopped() || installed.is_none() && (self.installed(id).is_some() || batch.is_some() && self.was_installed(id)) {
                return Err(Stuck::NothingNewer.into());
            }
            let (current, _) = self.index()?;
            let candidate = current.get(id).ok_or(Stuck::NothingNewer)?;
            if batch.is_some_and(|(item, _)| item.official_only && !candidate.official) {
                return Err(Stuck::NothingNewer.into());
            }
            if self.wanted(candidate, agreed, installed.as_ref(), expected)? != release {
                return Err(Stuck::NothingNewer.into());
            }
            Ok(())
        };
        let bytes = while_wanted(stop, self.download(id, release)).await;
        if expected.is_some() {
            recheck()?;
        }
        let bytes = bytes?;
        if stopped() {
            return Err(Stuck::NothingNewer.into());
        }
        self.does(id, Doing::Installing);
        let checked = Self::unpack(id, release, bytes).await;
        let (folder, package) = match checked {
            Ok(found) => found,
            Err(why) => {
                self.refused(id, release, &why);
                return Err(why.into());
            }
        };
        if batch.is_some_and(|(item, _)| item.mode == BatchMode::Stage) {
            return Ok(release.version_text().to_owned());
        }
        if release.runtime == PluginRuntime::Node && !stopped() {
            if expected.is_some() {
                recheck()?;
            }
            let prepared = while_wanted(stop, self.prepare_node(id)).await;
            if expected.is_some() && prepared.is_err() {
                recheck()?;
            }
            prepared?;
            self.does(id, Doing::Installing);
        }
        recheck()?;
        let source = if listing.official { Source::Official } else { Source::Market };
        let first = installed.is_none() && listing.official;
        let previous = self.now().previous.get(id).cloned().filter(|_| first);
        let off = batch.is_some_and(|(item, _)| item.mode == BatchMode::KeepOff)
            || first && previous.as_ref().map_or_else(|| package.manifest.off_at_first(), |old| !old.on);
        let done = self.install(folder.path().to_owned(), source, patience, installed, off).await;
        if let Err(why) = done {
            self.refused(id, release, &why);
            return Err(why.into());
        }
        self.remember(id, |known| {
            known.pin = author::pin(listing, release, Some(&known.pin));
            known.installed_once = true;
            known.refused = None;
        });
        if let Some(previous) = previous {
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
        }).await;
        if self.now().revoked.stops(id, release.version_text()).is_none()
            && let Err(error) = self.clear_revoked(id).await
        {
            log::warn!("{id}: {error}");
        }
        if release.runtime == PluginRuntime::Node {
            self.wake_node_plugins().await;
        }
        Ok(release.version_text().to_owned())
    }

    fn refused(&self, id: &str, release: &Release, why: &Stuck) {
        if matches!(why, Stuck::Refused(_) | Stuck::Damaged(_)) {
            self.remember(id, |known| known.refused = Some(release.version_text().to_owned()));
        }
    }

    async fn install(
        &self,
        folder: PathBuf,
        source: Source,
        patience: Patience,
        installed: Option<Plugin>,
        off: bool,
    ) -> Result<(), Stuck> {
        let done = match installed {
            Some(was) => self.kernel.install_checked(folder, source, patience, Some(was)).await,
            None => self.kernel.install_missing(folder, source, patience, off).await,
        };
        done.map(drop).map_err(|error| match error {
            InstallError::Changed => Stuck::NothingNewer,
            InstallError::Failed(why) => Stuck::Disk(why),
            InstallError::Refused(why) => Stuck::Refused(why),
        })
    }

    pub async fn install_file(&self, folder: PathBuf, official: bool) -> Result<bool, Stuck> {
        let package = Package::read_for_install(&folder).map_err(|error| match error {
            InstallError::Changed => Stuck::NothingNewer,
            InstallError::Failed(why) => Stuck::Disk(why),
            InstallError::Refused(why) => Stuck::Damaged(why),
        })?;
        let id = &*package.id;
        let _busy = self.busy(id)?;
        let result = async {
            let installed = self.installed(id);
            let source = if official { Source::Official } else { Source::File };
            source.may_bring(id).map_err(Stuck::Refused)?;
            if !package.runs_here() {
                return Err(Stuck::Refused(format!("{id} does not run on this system")));
            }
            if official {
                self.allows(id, &package.manifest.version)?;
                if self.installed(id).is_some_and(|was| super::is_older(&package.manifest.version, &was.version)) {
                    return Err(Stuck::NothingNewer);
                }
            } else {
                self.allows_local(id, &package.manifest.version)?;
            }
            if package.manifest.runtime == PluginRuntime::Node {
                self.prepare_node(id).await?;
            }
            self.does(id, Doing::Installing);
            self.install(folder, source, Patience::User, installed, false).await?;
            self.remember(id, |known| known.installed_once = true);
            if self.now().revoked.stops(id, &package.manifest.version).is_none()
                && let Err(error) = self.clear_revoked(id).await
            {
                log::warn!("{id}: {error}");
            }
            if package.manifest.runtime == PluginRuntime::Node {
                self.wake_node_plugins().await;
            }
            Ok(matches!(self.kernel.status(id), Some(app_kernel::Status::Off { why: Some(_) })))
        }.await;
        if let Err(why) = &result {
            self.report(id, why);
        }
        result
    }

    pub(super) fn remember(&self, id: &str, change: impl FnOnce(&mut Known)) {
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
        self.fetcher.package(wanted, &self.kept.downloads(), Arc::new(told)).await
    }

    async fn unpack(
        id: &str,
        release: &Release,
        bytes: Vec<u8>,
    ) -> Result<(tempfile::TempDir, Package), Stuck> {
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
        Ok((folder, package))
    }
}
