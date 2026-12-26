use std::{
    collections::BTreeSet,
    sync::atomic::{AtomicBool, Ordering},
};

use app_kernel::{Patience, Source};
use serde::{Deserialize, Serialize};

use super::{Agreed, Market, Stuck};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BatchMode {
    Install,
    Stage,
    KeepOff,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchItem {
    pub id: String,
    pub mode: BatchMode,
    pub official_only: bool,
}

impl BatchItem {
    pub fn official(id: String) -> Self {
        Self { id, mode: BatchMode::Install, official_only: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skipped {
    Present,
    Removed,
    Repeated,
    Busy,
    Paused,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Installed(String),
    Staged(String),
    Failed(Stuck),
    Skipped(Skipped),
}

impl Market {
    pub(super) fn note_present(&self) {
        let plugins = self.kernel.plugins();
        let mut now = self.now();
        let mut changed = false;
        for plugin in plugins {
            if !matches!(plugin.source, Source::Developer(_)) {
                let known = now.known.entry(plugin.id.to_string()).or_default();
                changed |= !known.installed_once;
                known.installed_once = true;
            }
        }
        if changed && let Err(why) = self.kept.know(&now.known) {
            log::warn!("the installed plugin list was not saved: {why}");
        }
    }

    pub(super) fn was_installed(&self, id: &str) -> bool {
        self.now().known.get(id).is_some_and(|known| known.installed_once || !known.pin.repository.is_empty())
    }

    pub fn pending(&self) -> Result<Vec<BatchItem>, String> {
        self.kept.pending()
    }

    pub async fn set_pending(&self, items: &[BatchItem]) -> Result<(), String> {
        let _guard = self.queue.lock().await;
        let mut seen = BTreeSet::new();
        let items: Vec<_> = items.iter().filter(|item| seen.insert(item.id.clone())).cloned().collect();
        self.kept.save_pending(&items)?;
        if !items.is_empty() {
            self.again.notify_one();
        }
        (self.tell)();
        Ok(())
    }

    pub async fn resume_pending(&self, mut report: impl FnMut(&BatchItem, Outcome)) -> Result<bool, String> {
        let _guard = self.queue.lock().await;
        let mut pending = self.pending()?;
        if pending.is_empty() {
            return Ok(false);
        }
        let stop = AtomicBool::new(false);
        let mut retry = false;
        let mut saved = Ok(());
        let items = pending.clone();
        self.batch(&items, &stop, |item, outcome| {
            match &outcome {
                Outcome::Installed(_) | Outcome::Staged(_) | Outcome::Skipped(Skipped::Present | Skipped::Removed) => {
                    pending.retain(|next| next.id != item.id);
                    saved = self.kept.save_pending(&pending);
                    if saved.is_err() {
                        stop.store(true, Ordering::Release);
                    }
                    (self.tell)();
                }
                Outcome::Failed(Stuck::Offline(_)) | Outcome::Skipped(Skipped::Paused | Skipped::Busy) => retry = true,
                _ => {}
            }
            report(item, outcome);
        }).await;
        saved.map(|()| retry)
    }

    fn skip(&self, item: &BatchItem) -> Option<Skipped> {
        if self.installed(&item.id).is_some() {
            return (item.mode != BatchMode::Stage).then_some(Skipped::Present);
        }
        self.was_installed(&item.id).then_some(Skipped::Removed)
    }

    pub async fn batch(
        &self,
        items: &[BatchItem],
        stop: &AtomicBool,
        mut report: impl FnMut(&BatchItem, Outcome),
    ) {
        self.note_present();
        let mut paused = false;
        let mut seen = BTreeSet::new();
        for item in items {
            let id = &item.id;
            let outcome = if stop.load(Ordering::Acquire) {
                Outcome::Skipped(Skipped::Stopped)
            } else if !seen.insert(id) {
                Outcome::Skipped(Skipped::Repeated)
            } else if let Some(skip) = self.skip(item) {
                Outcome::Skipped(skip)
            } else if paused {
                Outcome::Skipped(Skipped::Paused)
            } else {
                let done = self.put_one(id, Patience::Background, Agreed::Pressed, Some((item, stop))).await;
                match done {
                    Ok(version) if item.mode == BatchMode::Stage => Outcome::Staged(version),
                    Ok(version) => Outcome::Installed(version),
                    Err(_) if stop.load(Ordering::Acquire) => Outcome::Skipped(Skipped::Stopped),
                    Err(Stuck::Busy) => Outcome::Skipped(Skipped::Busy),
                    Err(Stuck::NothingNewer) => self.skip(item).map_or(Outcome::Failed(Stuck::NothingNewer), Outcome::Skipped),
                    Err(why) => {
                        paused = matches!(why, Stuck::Offline(_));
                        Outcome::Failed(why)
                    }
                }
            };
            report(item, outcome);
        }
    }
}
