use std::sync::Arc;

use fuyu_api::{Point, Surface, view::{self, Action}};
use serde_json::value::RawValue;

use super::{Board, Kernel, Placed, Table, lock, trail_time::TrailTime};

#[derive(Clone, Debug)]
pub struct TrailStamp {
    presence: Option<Arc<()>>,
    action: Option<Arc<()>>,
}

impl TrailStamp {
    const CONFLICT: Self = Self { presence: None, action: None };

    fn start(on: Option<&Action>) -> Self {
        let presence = Arc::new(());
        let action = on.map(|_| Arc::clone(&presence));
        Self { presence: Some(presence), action }
    }

    pub fn is_unique(&self) -> bool {
        self.presence.is_some()
    }

    pub fn same_presence(&self, other: &Self) -> bool {
        self.presence.as_ref().zip(other.presence.as_ref())
            .is_some_and(|(a, b)| Arc::ptr_eq(a, b))
    }

    pub fn same_action(&self, other: &Self) -> bool {
        self.action.as_ref().zip(other.action.as_ref())
            .is_some_and(|(a, b)| Arc::ptr_eq(a, b))
    }
}

pub(super) struct StoredTrail {
    on: Option<Action>,
    stamp: TrailStamp,
    pub(super) time: Option<TrailTime>,
}

pub(super) enum Publication {
    Valid(Action, u64),
    Unreadable { timed: bool },
}

pub(super) fn decode(content: &RawValue) -> Publication {
    #[derive(serde::Deserialize)]
    struct Timed {
        #[serde(rename = "ttl_ms")]
        _ttl: serde::de::IgnoredAny,
    }

    if let Some((on, ttl_ms)) = read(content) {
        Publication::Valid(on, ttl_ms)
    } else {
        let timed = content.get().len() <= view::BYTE_LIMIT && serde_json::from_str::<Timed>(content.get()).is_ok();
        Publication::Unreadable { timed }
    }
}

fn read(content: &RawValue) -> Option<(Action, u64)> {
    if content.get().len() > view::BYTE_LIMIT {
        return None;
    }
    let trail: view::Trail = serde_json::from_str(content.get()).ok()?;
    if let Some(sung) = trail.sung {
        sung.line.check_time().ok()?;
        sung.playhead.check_time().ok()?;
    }
    if !trail.on.is_empty() {
        trail.on.read::<serde::de::IgnoredAny>()?;
    }
    Some((trail.on, trail.ttl_ms))
}

impl Table {
    fn trail_members(&mut self, plugin: &str, id: &str) -> impl Iterator<Item = &mut StoredTrail> {
        let first = (Arc::<str>::from(plugin), Surface::new(Point::Collapsed, ""));
        self.all.range_mut(first..)
            .take_while(move |((owner, surface), _)| owner.as_ref() == plugin && surface.point == Point::Collapsed)
            .filter(move |((_, surface), _)| surface.id == id)
            .filter_map(|(_, stored)| stored.trail.as_deref_mut())
    }

    pub(super) fn place_trail(
        &mut self,
        key: &(Arc<str>, Surface),
        post: Publication,
    ) -> Box<StoredTrail> {
        let (on, time) = match post {
            Publication::Valid(on, ttl_ms) => (Some(on), TrailTime::start(ttl_ms)),
            Publication::Unreadable { .. } => (None, None),
        };
        if let Some(mut trail) = self.all.get_mut(key).and_then(|stored| stored.trail.take()) {
            trail.time = time;
            if trail.on != on {
                trail.on = on;
                if trail.stamp.is_unique() {
                    trail.stamp.action = trail.on.as_ref().map(|_| Arc::new(()));
                }
            }
            return trail;
        }
        let stamp = if let Some(other) = self.trail_members(&key.0, &key.1.id).next() {
            other.stamp = TrailStamp::CONFLICT;
            TrailStamp::CONFLICT
        } else {
            TrailStamp::start(on.as_ref())
        };
        Box::new(StoredTrail { on, stamp, time })
    }

    pub(super) fn trail_removed(&mut self, plugin: &str, surface: &Surface) {
        if surface.point != Point::Collapsed {
            return;
        }
        let mut remaining = self.trail_members(plugin, &surface.id);
        if let Some(only) = remaining.next() && remaining.next().is_none() {
            only.stamp = TrailStamp::start(only.on.as_ref());
        }
    }
}

impl Board {
    fn placed_trails(&self) -> Vec<(Placed, TrailStamp)> {
        let table = lock(&self.0);
        let now = tokio::time::Instant::now();
        table.all.iter().filter_map(|((plugin, surface), stored)| {
            if stored.trail_expired(now) {
                return None;
            }
            let trail = stored.trail.as_ref()?;
            Some((stored.placed(plugin, surface), trail.stamp.clone()))
        }).collect()
    }
}

impl Kernel {
    pub fn placed_trails(&self) -> Vec<(Placed, TrailStamp)> {
        self.0.board.placed_trails()
    }
}

#[cfg(test)]
mod tests;
