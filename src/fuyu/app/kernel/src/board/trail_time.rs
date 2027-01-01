use std::{sync::{Arc, Weak}, time::Duration};

use fuyu_api::{Point, Surface};
use tokio::time::Instant;

use super::{Board, Package, Stored, Table, lock, trail_stamp::Publication};
use crate::news::News;

const MAX_WAIT: Duration = Duration::from_secs(30 * 24 * 60 * 60);

pub(super) struct TrailTime {
    since: Instant,
    ttl: Duration,
}

impl TrailTime {
    pub(super) fn start(ttl_ms: u64) -> Option<Self> {
        (ttl_ms != 0).then(|| Self { since: Instant::now(), ttl: Duration::from_millis(ttl_ms) })
    }

    fn remaining(&self, now: Instant) -> Duration {
        self.ttl.saturating_sub(now.saturating_duration_since(self.since))
    }
}

pub(crate) struct TrailDeadline {
    pub at: Instant,
    key: (Arc<str>, Surface),
    revision: u64,
    owner: Weak<Package>,
}

impl Stored {
    pub(super) fn trail_time(&self) -> Option<&TrailTime> {
        self.trail.as_ref()?.time.as_ref()
    }

    pub(super) fn trail_expired(&self, now: Instant) -> bool {
        self.trail_time().is_some_and(|time| time.remaining(now).is_zero())
    }
}

impl Table {
    fn trails(&self, plugin: &Arc<str>) -> impl Iterator<Item = (&(Arc<str>, Surface), &Stored)> {
        let first = (plugin.clone(), Surface::new(Point::Collapsed, ""));
        self.all.range(first..).take_while(move |((owner, surface), _)| {
            owner == plugin && surface.point == Point::Collapsed
        })
    }

    fn take_trails(
        &mut self, plugin: &Arc<str>, remove: impl Fn(&Surface, &Stored) -> bool,
    ) -> Vec<Surface> {
        let keys: Vec<_> = self.trails(plugin)
            .filter(|((_, surface), item)| remove(surface, item))
            .map(|(key, _)| key.clone())
            .collect();
        keys.into_iter().map(|key| {
            self.all.remove(&key);
            self.trail_removed(&key.0, &key.1);
            key.1
        }).collect()
    }

    pub(super) fn before_trail(
        &mut self, key: &(Arc<str>, Surface), post: &Publication, revision: u64,
    ) -> Result<Vec<Surface>, (u64, String)> {
        let now = Instant::now();
        if let Publication::Unreadable { timed } = post
            && (*timed || self.all.get(key).is_some_and(|old| old.trail_time().is_some()))
        {
            return Err((revision, "收起条更新无效 / Invalid update for a timed trail".into()));
        }
        Ok(self.take_trails(&key.0, |_, item| item.trail_expired(now)))
    }
}

impl Board {
    pub(crate) fn take_old_trails(&self, plugin: &Arc<str>, keep: impl Fn(&Surface) -> bool) -> Vec<Surface> {
        lock(&self.0).take_trails(plugin, |surface, _| !keep(surface))
    }

    pub(crate) fn next_trail(&self, plugin: &Arc<str>) -> Option<TrailDeadline> {
        let table = lock(&self.0);
        let now = Instant::now();
        let (wait, key, item) = table.trails(plugin)
            .filter_map(|(key, item)| Some((item.trail_time()?.remaining(now), key, item)))
            .min_by_key(|(wait, ..)| *wait)?;
        Some(TrailDeadline {
            at: now.checked_add(wait.min(MAX_WAIT))?,
            key: key.clone(),
            revision: item.revision,
            owner: item.answer_owner.clone(),
        })
    }

    pub(crate) fn expire_trail(&self, due: TrailDeadline, now: Instant) -> Option<Surface> {
        let mut table = lock(&self.0);
        let item = table.all.get(&due.key)?;
        if item.revision != due.revision || !item.answer_owner.ptr_eq(&due.owner) || !item.trail_expired(now) {
            return None;
        }
        table.all.remove(&due.key);
        table.trail_removed(&due.key.0, &due.key.1);
        Some(due.key.1)
    }

    pub(super) fn notify_expired(&self, plugin: &Arc<str>, expired: Vec<Surface>) {
        if !expired.is_empty() && let Some(shared) = self.1.get().and_then(Weak::upgrade) {
            for surface in expired {
                shared.tell(News::Placed { plugin: plugin.clone(), surface });
            }
        }
    }
}
