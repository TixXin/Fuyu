use std::{sync::Arc, time::Duration};

use app_kernel::{Patience, Source, Status, Why};

use super::{
    Document, INDEX, Index, List, Market, REVOKED, Revoked, Seen, Stuck, Unsealed,
    putting::Agreed, sign::Key, unseal,
};

const TEXT_MOST: usize = 8 << 20;
const SIGNATURE_MOST: usize = 64 << 10;
const FIRST: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const AFTER_TROUBLE: Duration = Duration::from_secs(10 * 60);

enum Came<T> {
    Same,
    New { read: T, text: Vec<u8>, signature: Vec<u8> },
}

struct Checking<'a>(&'a Market);

impl Drop for Checking<'_> {
    fn drop(&mut self) {
        self.0.now().is_checking = false;
        (self.0.tell)();
    }
}

impl Market {
    async fn sealed<T: Document>(&self, name: &str, keys: &[Key], seen: u64, last: Option<&[u8]>) -> Result<Came<T>, Stuck> {
        let url = self.place.of(name);
        let mut worst = None;
        for (way, url) in self.fetcher.ways(&url) {
            let came = async {
                let signature = self.fetcher.small(format!("{url}.sig"), SIGNATURE_MOST).await;
                let signature = signature.map_err(Stuck::Offline)?;
                if last == Some(&*signature) {
                    return Ok(Came::Same);
                }
                let text = self.fetcher.small(url, TEXT_MOST).await.map_err(Stuck::Offline)?;
                let read = unseal::<T>(&text, &signature, keys, seen, self.place.hosts).map_err(|why| match why {
                    Unsealed::NotSigned | Unsealed::Older { .. } => Stuck::NotTrusted(why.to_string()),
                    Unsealed::Unread(_) => Stuck::Damaged(why.to_string()),
                })?;
                if !read.head().is_fresh((self.clock)(), T::DAYS) {
                    return Err(Stuck::Expired);
                }
                Ok(Came::New { read, text, signature })
            };
            match came.await {
                Ok(came) => {
                    self.fetcher.worked(way);
                    return Ok(came);
                }
                Err(why) => {
                    let is_worse = !matches!(why, Stuck::Offline(_));
                    if worst.is_none() || is_worse && matches!(worst, Some(Stuck::Offline(_))) {
                        worst = Some(why);
                    }
                }
            }
        }
        Err(worst.unwrap_or(Stuck::Expired))
    }

    async fn fetch_revoked(&self) -> Result<(), Stuck> {
        let mut revoked = Revoked::clone(&self.now().revoked);
        let seen = revoked.serial().unwrap_or_default();
        let came = self.sealed::<List>(REVOKED, &self.place.trust.revocation, seen, None).await?;
        if let Came::New { read, .. } = came {
            revoked.add(read);
            self.kept.revoke(&revoked).map_err(Stuck::Disk)?;
            self.now().revoked = Arc::new(revoked);
        }
        Ok(())
    }

    async fn fetch_index(&self) -> Result<(), Stuck> {
        let at = (self.clock)();
        let now = self.now().index.clone();
        let is_fresh = now.as_ref().is_some_and(|index| index.head().is_fresh(at, Index::DAYS));
        let last = self.kept.sealed(INDEX).filter(|_| is_fresh).map(|(_, signature)| signature);
        let seen = self.kept.seen().serial.max(now.map_or(0, |index| index.head.serial));
        let came = self.sealed::<Index>(INDEX, &self.place.trust.index, seen, last.as_deref()).await?;
        let serial = match came {
            Came::Same => seen,
            Came::New { read, text, signature } => {
                for why in &read.unread {
                    log::warn!("something in the market is left out: {why}");
                }
                self.kept.keep_sealed(INDEX, &text, &signature).map_err(Stuck::Disk)?;
                let serial = read.head.serial;
                self.now().index = Some(Arc::new(read));
                serial
            }
        };
        self.kept.see(&Seen { serial, at }).map_err(Stuck::Disk)?;
        self.now().checked = Some(at);
        Ok(())
    }

    pub async fn refresh(&self) -> Result<(), Stuck> {
        {
            let mut now = self.now();
            if std::mem::replace(&mut now.is_checking, true) {
                return Ok(());
            }
        }
        let checking = Checking(self);
        (self.tell)();
        let revoked = self.fetch_revoked().await;
        let index = self.fetch_index().await;
        self.apply_revoked().await;
        let whole = index.and(revoked);
        if whole.is_ok()
            && let Some(index) = self.now().index.clone()
        {
            let all = index.listings.iter().flat_map(|listing| &listing.releases);
            let listed: Vec<&str> = all.map(|release| release.sha256.as_str()).collect();
            self.kept.drop_parts(|name| listed.contains(&name));
        }
        self.now().trouble = whole.clone().err();
        drop(checking);
        whole
    }

    pub async fn apply_revoked(&self) {
        let revoked = Arc::clone(&self.now().revoked);
        for plugin in self.kernel.plugins() {
            if matches!(plugin.source, Source::Developer(_)) {
                continue;
            }
            let entry = revoked.stops(&plugin.id, &plugin.version);
            let too_old = plugin.source != Source::Official && revoked.others_need_more_than(&self.version);
            let was = matches!(plugin.status, Status::Off { why: Some(Why::Revoked { .. }) });
            let done = match (entry, was) {
                (Some(entry), false) if !matches!(plugin.status, Status::Off { .. }) => {
                    let detail = entry.reason.get(&(self.locale)()).to_owned();
                    self.kernel.turn_off(&plugin.id, Why::Revoked { detail }).await
                }
                (None, false) if too_old && !matches!(plugin.status, Status::Off { .. }) => {
                    let zh = (self.locale)().starts_with("zh");
                    let detail = if zh { "先更新浮屿，才能再用别人做的插件" } else { "Update Fuyu to use plugins from others again" };
                    self.kernel.turn_off(&plugin.id, Why::Revoked { detail: detail.into() }).await
                }
                (None, true) if !too_old => self.kernel.no_longer_revoked(&plugin.id).await,
                _ => Ok(()),
            };
            if let Err(error) = done {
                log::warn!("{}: {error}", plugin.id);
            }
        }
    }

    pub async fn keep_up(&self) {
        for plugin in self.kernel.plugins() {
            if !self.now().chosen.by_itself {
                return;
            }
            if !matches!(plugin.source, Source::Official | Source::Market) {
                continue;
            }
            match self.put(&plugin.id, Patience::Background, Agreed::OnlyByItself).await {
                Ok(version) => log::info!("{} {} is now {version}", plugin.id, plugin.version),
                Err(Stuck::NothingNewer | Stuck::Busy) => {}
                Err(Stuck::Expired) => return,
                Err(why) => log::warn!("{} was not updated: {why}", plugin.id),
            }
        }
    }

    pub fn look_again(&self) {
        if self.now().trouble.is_some() {
            self.again.notify_one();
        }
    }

    pub async fn run(self: Arc<Self>) {
        self.apply_revoked().await;
        tokio::time::sleep(FIRST).await;
        let mut wait = AFTER_TROUBLE;
        loop {
            let went_well = self.refresh().await;
            if let Err(why) = &went_well {
                log::info!("the market: {why}");
            }
            self.keep_up().await;
            let rest = if went_well.is_ok() { EVERY } else { wait };
            wait = if went_well.is_ok() { AFTER_TROUBLE } else { (wait * 2).min(EVERY) };
            tokio::select! {
                () = tokio::time::sleep(rest) => {}
                () = self.again.notified() => tokio::time::sleep(Duration::from_secs(2)).await,
            }
        }
    }
}
