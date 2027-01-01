use std::sync::{Arc, Weak, atomic::Ordering};

use fuyu_api::{Closed, DeliveryState, Inbound, Surface};
use tokio::sync::mpsc::WeakUnboundedSender;

use super::{After, Msg, Phase, Queued, Status, Unit};
use crate::{Package, lock, shared::{Book, Shared, UnitHandle}};

#[cfg(test)]
mod tests;

#[derive(Clone)]
pub(crate) struct BannerRecipient {
    channel: WeakUnboundedSender<Msg>,
    since: u64,
}

#[derive(Clone)]
pub(crate) struct BannerNotice {
    recipient: BannerRecipient,
    owner: Weak<Package>,
    surface: Surface,
    event: Event,
}

#[derive(Clone, Copy)]
enum Event {
    Unavailable(u64),
    Closed(Closed),
}

impl BannerRecipient {
    pub(crate) fn capture(shared: &Shared, plugin: &str, owner: &Weak<Package>) -> Option<Self> {
        let book = lock(&shared.book);
        if !owner.ptr_eq(&Arc::downgrade(book.packages.get(plugin)?)) {
            return None;
        }
        Some(Self {
            channel: book.units.get(plugin)?.tx.downgrade(),
            since: book.roster.plugins.get(plugin)?.since,
        })
    }

    pub(crate) fn notify(
        self, shared: &Shared, plugin: &str, owner: Weak<Package>, surface: Surface,
        unavailable: Option<u64>, why: Closed,
    ) {
        let notice = BannerNotice { recipient: self, owner, surface, event: Event::Closed(why) };
        let book = lock(&shared.book);
        let Some(unit) = notice.target(shared, &book, plugin) else { return };
        if let Some(revision) = unavailable {
            let delivery = BannerNotice { event: Event::Unavailable(revision), ..notice.clone() };
            let _ = unit.tx.send(Msg::BannerNotice(delivery));
        }
        let _ = unit.tx.send(Msg::BannerNotice(notice));
    }
}

impl BannerNotice {
    fn target<'a>(&self, shared: &Shared, book: &'a Book, plugin: &str) -> Option<&'a UnitHandle> {
        let (package, unit) = book.press_candidate(plugin)?;
        let entry = book.roster.plugins.get(plugin)?;
        if shared.closing.load(Ordering::SeqCst) || entry.since != self.recipient.since
            || !self.owner.ptr_eq(&Arc::downgrade(package)) || package.id.as_ref() != plugin
            || package.manifest.id != plugin || package.manifest.runtime != entry.runtime
            || package.manifest.version != entry.version || package.folder != shared.packages().join(&entry.folder)
            || unit.tx.is_closed() || !unit.tx.same_channel(&self.recipient.channel.upgrade()?)
        {
            return None;
        }
        Some(unit)
    }

    pub(super) fn message(&self) -> Inbound {
        let surface = self.surface.clone();
        match self.event {
            Event::Unavailable(revision) => Inbound::Delivery { surface, revision, state: DeliveryState::Unavailable },
            Event::Closed(why) => Inbound::Closed { surface, why },
        }
    }
}

impl Unit {
    pub(super) fn owns_banner_notice(&self, notice: &BannerNotice) -> bool {
        self.accepts_banner_notice(notice, &lock(&self.shared.book))
    }

    fn accepts_banner_notice(&self, notice: &BannerNotice, book: &Book) -> bool {
        if self.closing || self.trial.is_some()
            || matches!(self.phase, Phase::Off | Phase::Resting
                | Phase::Stopping { then: After::Rest { .. } | After::Off { .. }, .. })
            || (self.held.is_some() && !matches!(self.phase, Phase::Starting { .. }))
            || !self.package.as_ref().is_some_and(|active| notice.owner.ptr_eq(&Arc::downgrade(active)))
        {
            return false;
        }
        notice.target(&self.shared, book, &self.id).is_some_and(|unit| {
            unit.tx.same_channel(&self.tx) && Arc::ptr_eq(&unit.status, &self.status)
                && matches!(*lock(&self.status), Status::Running | Status::Idle | Status::Starting | Status::Waiting { .. })
        })
    }

    pub(super) fn enqueue_banner_notice(&mut self, notice: BannerNotice) {
        let idle = matches!(self.phase, Phase::Idle);
        if idle && !matches!(notice.event, Event::Unavailable(_) | Event::Closed(Closed::Dismissed)) {
            return;
        }
        if self.owns_banner_notice(&notice) {
            self.queue.push_back(Queued::BannerNotice(notice));
            if idle {
                self.launch();
            }
        }
    }

    pub(super) fn discard_banner_notices(&mut self) {
        self.queue.retain(|queued| !matches!(queued, Queued::BannerNotice(_)));
    }

    pub(super) fn recheck_banner_notices(&self, texts: &mut [String], notices: Vec<(usize, BannerNotice)>) -> bool {
        if notices.is_empty() { return false; }
        let book = lock(&self.shared.book);
        let mut removed = false;
        for (index, notice) in notices {
            if !self.accepts_banner_notice(&notice, &book) {
                texts[index].clear();
                removed = true;
            }
        }
        removed
    }
}
