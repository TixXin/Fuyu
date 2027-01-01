use std::{sync::Arc, time::Duration};

use app_kernel::{Patience, Source, Status, Why};
use futures::{StreamExt, stream::FuturesUnordered};

use super::{
    Document, INDEX, Index, List, Market, REVOKED, Revoked, Seen, Stuck, Unsealed,
    putting::Agreed, sign::Key, unseal,
};

const TEXT_MOST: usize = 8 << 20;
const SIGNATURE_MOST: usize = 64 << 10;
const FIRST: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const AFTER_TROUBLE: Duration = Duration::from_secs(10 * 60);
const RETRY_BATCH: Duration = Duration::from_secs(30);
const FOR_THE_OTHERS: Duration = Duration::from_secs(5);

enum Came<T> {
    Same,
    New { read: T, text: Vec<u8>, signature: Vec<u8> },
}

impl<T: Document> Came<T> {
    fn serial(&self) -> u64 {
        match self {
            Self::Same => 0,
            Self::New { read, .. } => read.head().serial,
        }
    }
}

fn is_better<T: Document>(this: &Result<Came<T>, Stuck>, than: &Result<Came<T>, Stuck>) -> bool {
    match (this, than) {
        (Ok(this), Ok(than)) => this.serial() > than.serial(),
        (Ok(_), Err(_)) => true,
        (Err(this), Err(Stuck::Offline(_))) => !matches!(this, Stuck::Offline(_)),
        _ => false,
    }
}

struct Checking<'a> {
    market: &'a Market,
    done: Option<Result<(), Stuck>>,
}

impl Drop for Checking<'_> {
    fn drop(&mut self) {
        let tx = {
            let mut now = self.market.now();
            now.is_checking = false;
            now.checking.take()
        };
        if let (Some(tx), Some(done)) = (tx, self.done.take()) {
            let _ = tx.send(Some(done));
        }
        (self.market.tell)();
    }
}

impl Market {
    async fn sealed_at<T: Document>(&self, url: String, keys: &[Key], seen: u64, last: Option<&[u8]>) -> Result<Came<T>, Stuck> {
        let signature = self.fetcher.small(format!("{url}.sig"), SIGNATURE_MOST).await;
        let signature = signature.map_err(Stuck::Offline)?;
        if last == Some(&*signature) {
            return Ok(Came::Same);
        }
        let text = self.fetcher.small(url, TEXT_MOST).await.map_err(Stuck::Offline)?;
        let read = unseal::<T>(&text, &signature, keys, seen, self.place.hosts).map_err(|why| match why {
            Unsealed::NotSigned => Stuck::NotTrusted(why.to_string()),
            Unsealed::Older { .. } => Stuck::Behind(why.to_string()),
            Unsealed::Unread(_) => Stuck::Damaged(why.to_string()),
        })?;
        if !read.head().is_fresh((self.clock)(), T::DAYS) {
            return Err(Stuck::Expired);
        }
        Ok(Came::New { read, text, signature })
    }

    async fn sealed<T: Document>(&self, name: &str, keys: &[Key], seen: u64, last: Option<&[u8]>) -> Result<Came<T>, Stuck> {
        let url = self.place.of(name);
        let mut best = self.sealed_at(url.clone(), keys, seen, last).await;
        if best.is_ok() {
            return best;
        }
        let mirrored = self.fetcher.mirrored(&url).into_iter();
        let mut others: FuturesUnordered<_> = mirrored.map(|url| self.sealed_at(url, keys, seen, last)).collect();
        loop {
            let next = match &best {
                Ok(_) => tokio::time::timeout(FOR_THE_OTHERS, others.next()).await.unwrap_or_default(),
                Err(_) => others.next().await,
            };
            let Some(came) = next else { return best };
            if is_better(&came, &best) {
                best = came;
            }
        }
    }

    async fn list(&self, seen: u64) -> Result<List, Stuck> {
        match self.sealed::<List>(REVOKED, &self.place.trust.revocation, seen, None).await? {
            Came::New { read, .. } => Ok(read),
            Came::Same => Err(Stuck::Expired),
        }
    }

    fn revoke(&self, list: List) -> Result<(), Stuck> {
        let mut revoked = Revoked::clone(&self.now().revoked);
        revoked.add(list);
        self.kept.revoke(&revoked).map_err(Stuck::Disk)?;
        self.now().revoked = Arc::new(revoked);
        Ok(())
    }

    async fn fetch_revoked(&self) -> Result<(), Stuck> {
        let seen = self.now().revoked.serial().unwrap_or_default();
        self.list(seen).await.and_then(|list| self.revoke(list))
    }

    async fn fetch_missing_revoked(&self) -> Result<(), Stuck> {
        let needed = {
            let now = self.now();
            Some(now.needed()).filter(|needed| now.revoked.is_behind(*needed))
        };
        let Some(needed) = needed else { return Ok(()) };
        let list = self.list(needed).await.map_err(|why| if matches!(why, Stuck::Behind(_)) { Stuck::Expired } else { why });
        list.and_then(|list| self.revoke(list))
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
        loop {
            let mut waiting = {
                let mut now = self.now();
                if let Some(tx) = &now.checking {
                    Some(tx.subscribe())
                } else {
                    now.is_checking = true;
                    now.checking = Some(tokio::sync::watch::channel(None).0);
                    None
                }
            };
            if let Some(rx) = &mut waiting {
                if let Some(done) = rx.borrow_and_update().clone() {
                    return done;
                }
                let _ = rx.changed().await;
                if let Some(done) = rx.borrow_and_update().clone() {
                    return done;
                }
                continue;
            }
            let mut checking = Checking { market: self, done: None };
            (self.tell)();
            let revoked = self.fetch_revoked().await;
            let index = self.fetch_index().await;
            let revoked = match revoked {
                Ok(()) => self.fetch_missing_revoked().await,
                Err(why) => Err(why),
            };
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
            checking.done = Some(whole.clone());
            drop(checking);
            return whole;
        }
    }

    pub(super) async fn clear_revoked(&self, id: &str) -> Result<(), String> {
        let is_revoked = matches!(self.kernel.status(id), Some(Status::Off { why: Some(Why::Revoked { .. }) }));
        if !is_revoked {
            if self.now().known.get(id).is_some_and(|known| known.off_before_revoked) {
                self.remember(id, |known| known.off_before_revoked = false);
            }
            return Ok(());
        }
        let keep_off = self.now().known.get(id).is_some_and(|known| known.off_before_revoked);
        let done = if keep_off {
            self.kernel.turn_off(id, Why::User).await
        } else {
            self.kernel.no_longer_revoked(id).await
        };
        if done.is_ok() {
            self.remember(id, |known| known.off_before_revoked = false);
        }
        done
    }

    pub async fn apply_revoked(&self) {
        let (revoked, is_known) = {
            let now = self.now();
            (Arc::clone(&now.revoked), !now.revoked.is_behind(now.needed()))
        };
        for plugin in self.kernel.plugins() {
            if matches!(plugin.source, Source::Developer(_)) {
                continue;
            }
            let entry = revoked.stops(&plugin.id, &plugin.version);
            let too_old = plugin.source != Source::Official && revoked.others_need_more_than(&self.version);
            let was = matches!(plugin.status, Status::Off { why: Some(Why::Revoked { .. }) });
            let user_off = matches!(plugin.status, Status::Off { why: Some(Why::User) });
            let done = match (entry, was) {
                (Some(entry), false) => {
                    let detail = entry.reason.get(&(self.locale)()).to_owned();
                    let done = self.kernel.turn_off(&plugin.id, Why::Revoked { detail }).await;
                    if done.is_ok() {
                        self.remember(&plugin.id, |known| known.off_before_revoked = user_off);
                    }
                    done
                }
                (None, false) if too_old => {
                    let zh = (self.locale)().starts_with("zh");
                    let detail = if zh { "先更新浮屿，才能再用别人做的插件" } else { "Update Fuyu to use plugins from others again" };
                    let done = self.kernel.turn_off(&plugin.id, Why::Revoked { detail: detail.into() }).await;
                    if done.is_ok() {
                        self.remember(&plugin.id, |known| known.off_before_revoked = user_off);
                    }
                    done
                }
                (None, true) if !too_old && is_known => self.clear_revoked(&plugin.id).await,
                _ => Ok(()),
            };
            if let Err(error) = done {
                log::warn!("{}: {error}", plugin.id);
            }
        }
    }

    pub async fn keep_up(&self) {
        self.ensure_node().await;
        for plugin in self.kernel.plugins() {
            if !self.now().chosen.by_itself {
                return;
            }
            if !matches!(plugin.source, Source::Official | Source::Market) {
                continue;
            }
            match self.put(&plugin.id, Patience::Background, Agreed::OnlyByItself).await {
                Ok(version) => {
                    log::info!("{} {} is now {version}", plugin.id, plugin.version);
                    self.put_after(&plugin.id, &self.company(&plugin.id)).await;
                }
                Err(Stuck::NothingNewer | Stuck::Busy) => {}
                Err(Stuck::Expired) => return,
                Err(why) => log::warn!("{} was not updated: {why}", plugin.id),
            }
        }
    }

    pub fn look_again(&self) {
        if self.now().trouble.is_some() || self.pending().is_ok_and(|items| !items.is_empty()) {
            self.again.notify_one();
        }
    }

    pub async fn run(self: Arc<Self>) {
        self.apply_revoked().await;
        if self.pending().is_ok_and(|items| items.is_empty()) {
            tokio::select! {
                () = tokio::time::sleep(FIRST) => {}
                () = self.again.notified() => {}
            }
        }
        let mut wait = AFTER_TROUBLE;
        loop {
            let went_well = self.refresh().await;
            if let Err(why) = &went_well {
                log::info!("the market: {why}");
            }
            let retry = if went_well.is_err() && self.index().is_err() {
                matches!(went_well, Err(Stuck::Offline(_))) && self.pending().is_ok_and(|items| !items.is_empty())
            } else {
                self.resume_pending(|item, outcome| {
                    if let super::Outcome::Failed(why) = outcome {
                        log::warn!("{} was not installed: {why}", item.id);
                    }
                }).await.unwrap_or_else(|why| {
                    log::warn!("the pending installation list could not be saved or read: {why}");
                    false
                })
            };
            self.keep_up().await;
            let rest = if retry { RETRY_BATCH } else if went_well.is_ok() { EVERY } else { wait };
            wait = if went_well.is_ok() { AFTER_TROUBLE } else { (wait * 2).min(EVERY) };
            tokio::select! {
                () = tokio::time::sleep(rest) => {}
                () = self.again.notified() => tokio::time::sleep(Duration::from_secs(2)).await,
            }
        }
    }
}
