use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, OnceLock, Weak},
};

use fuyu_api::{Closed, DeliveryState, Point, Surface};
use serde_json::value::RawValue;
use tokio::{sync::watch, time::Instant};

use crate::{Kernel, Package, lock, shared::Shared, unit::Msg};

#[derive(Debug, Clone)]
pub struct Placed {
    pub plugin: Arc<str>,
    pub surface: Surface,
    pub content: Arc<RawValue>,
    pub revision: u64,
    pub by_user: bool,
}

struct Stored {
    delivery: Option<DeliveryState>,
    acted: bool,
    pending: Weak<()>,
    answer_owner: Weak<Package>,
    content: Arc<RawValue>,
    revision: u64,
    run: u64,
    by_user: bool,
}

#[derive(Default)]
struct Table {
    revision: u64,
    notices: BTreeMap<(Arc<str>, Surface), u64>,
    all: BTreeMap<(Arc<str>, Surface), Stored>,
}

#[derive(Default)]
pub(crate) struct Board(Mutex<Table>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnswerOutcome {
    Queued,
    NotQueued,
    Unknown,
    Stale,
}

#[derive(Clone)]
#[must_use]
pub struct AnswerTicket(Arc<Submission>);

struct Submission {
    shared: Weak<Shared>,
    key: (Arc<str>, Surface),
    revision: u64,
    index: usize,
    receipt: OnceLock<watch::Receiver<AnswerOutcome>>,
}

pub(crate) struct AnswerClaim {
    request: Arc<Submission>,
    token: Arc<()>,
    pub owner: Weak<Package>,
    pub pressed: Instant,
}

pub(crate) struct PendingAnswer {
    claim: Option<AnswerClaim>,
    reply: watch::Sender<AnswerOutcome>,
}

impl PendingAnswer {
    pub fn receive(mut self) -> (AnswerClaim, watch::Sender<AnswerOutcome>) {
        (self.claim.take().unwrap(), self.reply.clone())
    }
}

impl Drop for PendingAnswer {
    fn drop(&mut self) {
        if let Some(claim) = self.claim.take() {
            drop(claim);
            self.reply.send_replace(AnswerOutcome::NotQueued);
        }
    }
}

pub(crate) struct Admission<'a> {
    table: MutexGuard<'a, Table>,
    key: &'a (Arc<str>, Surface),
}

impl Admission<'_> {
    pub fn queued(mut self) {
        let item = self.table.all.get_mut(self.key).unwrap();
        item.acted = true;
        item.pending = Weak::new();
    }
}

impl AnswerClaim {
    pub fn plugin(&self) -> &str {
        &self.request.key.0
    }

    pub fn surface(&self) -> &Surface {
        &self.request.key.1
    }

    pub fn index(&self) -> usize {
        self.request.index
    }

    pub fn content(&self, board: &Board) -> Option<Arc<RawValue>> {
        let table = lock(&board.0);
        let item = table.all.get(&self.request.key)?;
        self.matches(item).then(|| Arc::clone(&item.content))
    }

    fn matches(&self, item: &Stored) -> bool {
        item.available(self.request.revision)
            && item.pending.ptr_eq(&Arc::downgrade(&self.token))
            && item.answer_owner.ptr_eq(&self.owner)
    }

    pub fn admission<'a>(&'a self, board: &'a Board) -> Option<Admission<'a>> {
        let table = lock(&board.0);
        let key = &self.request.key;
        self.matches(table.all.get(key)?).then_some(Admission { table, key })
    }
}

impl Stored {
    fn available(&self, revision: u64) -> bool {
        self.revision == revision && !self.acted && self.delivery != Some(DeliveryState::Unavailable)
    }
}

impl AnswerTicket {
    pub(crate) fn new(shared: &Arc<Shared>, plugin: &str, id: &str, revision: u64, index: usize) -> Self {
        Self(Arc::new(Submission {
            shared: Arc::downgrade(shared),
            key: (Arc::from(plugin), Surface::new(Point::Banner, id)),
            revision,
            index,
            receipt: OnceLock::new(),
        }))
    }

    pub fn submit(&self) {
        let pressed = Instant::now();
        let (reply, receipt) = watch::channel(AnswerOutcome::Unknown);
        if self.0.receipt.set(receipt).is_err() {
            return;
        }
        let Some(shared) = self.0.shared.upgrade() else {
            reply.send_replace(AnswerOutcome::NotQueued);
            return;
        };
        match self.reserve(&shared.board, pressed) {
            Ok(claim) => {
                let pending = PendingAnswer { claim: Some(claim), reply };
                shared.send_answer(&self.0.key.0, pending);
            }
            Err(outcome) => {
                reply.send_replace(outcome);
            }
        }
    }

    fn reserve(&self, board: &Board, pressed: Instant) -> Result<AnswerClaim, AnswerOutcome> {
        use AnswerOutcome::{NotQueued, Stale};
        let mut table = board.0.try_lock().map_err(|_| NotQueued)?;
        let item = table.all.get_mut(&self.0.key).ok_or(Stale)?;
        if !item.available(self.0.revision) || item.answer_owner.strong_count() == 0 {
            return Err(Stale);
        }
        if item.pending.strong_count() != 0 {
            return Err(NotQueued);
        }
        let token = Arc::new(());
        item.pending = Arc::downgrade(&token);
        Ok(AnswerClaim {
            request: Arc::clone(&self.0),
            token,
            owner: item.answer_owner.clone(),
            pressed,
        })
    }

    pub fn outcome(&self) -> AnswerOutcome {
        self.0.receipt.get().map_or(AnswerOutcome::Unknown, |reply| *reply.borrow())
    }

    pub async fn wait(&self) -> AnswerOutcome {
        let Some(mut receipt) = self.0.receipt.get().cloned() else {
            return AnswerOutcome::Unknown;
        };
        if *receipt.borrow_and_update() == AnswerOutcome::Unknown {
            let _ = receipt.changed().await;
        }
        *receipt.borrow()
    }
}

pub const fn most(point: Point) -> usize {
    match point {
        Point::Header | Point::Center | Point::Hover | Point::Tray => 1,
        Point::IslandPage | Point::Collapsed | Point::Line | Point::Onboarding => 2,
        Point::SideDock | Point::Settings => 4,
        Point::Widget | Point::Window => 8,
        Point::Banner => 50,
        _ => 0,
    }
}

impl Board {
    pub fn put(
        &self,
        plugin: &Arc<str>,
        surface: &Surface,
        content: Arc<RawValue>,
        run: u64,
        by_user: bool,
    ) -> Result<Option<u64>, (u64, String)> {
        self.put_from(plugin, surface, content, run, by_user, Weak::new())
    }

    pub fn put_from(
        &self,
        plugin: &Arc<str>,
        surface: &Surface,
        content: Arc<RawValue>,
        run: u64,
        by_user: bool,
        answer_owner: Weak<Package>,
    ) -> Result<Option<u64>, (u64, String)> {
        let mut table = lock(&self.0);
        let key = (Arc::clone(plugin), surface.clone());
        if surface.point == Point::Banner && !by_user
            && let Some(stored) = table.all.get(&key)
            && stored.run == run && stored.answer_owner.ptr_eq(&answer_owner)
            && !stored.by_user && stored.content.get() == content.get()
        {
            return Ok(None);
        }
        table.revision += 1;
        let revision = table.revision;
        if table.notices.contains_key(&key) {
            return Err((revision, "this notification is already on the system".into()));
        }
        if !table.all.contains_key(&key) {
            let there = table
                .all
                .keys()
                .filter(|(owner, other)| owner == plugin && other.point == surface.point)
                .count();
            let most = most(surface.point);
            if there >= most {
                return Err((revision, format!(
                    "{} takes {most} at most, so {} is left out",
                    surface.point.name(),
                    surface.id
                )));
            }
        }
        let before = table.all.insert(
            key,
            Stored {
                delivery: None,
                acted: false,
                pending: Weak::new(),
                answer_owner,
                content,
                revision,
                run,
                by_user,
            },
        );
        Ok(before.filter(|stored| stored.delivery.is_none()).map(|stored| stored.revision))
    }

    fn retire_banner(&self, plugin: &str, id: &str, revision: u64) -> Option<Stored> {
        let key = (Arc::<str>::from(plugin), Surface::new(Point::Banner, id));
        let mut table = lock(&self.0);
        if table.all.get(&key)?.revision != revision {
            return None;
        }
        table.all.remove(&key)
    }

    pub fn remove(&self, plugin: &Arc<str>, surface: &Surface) -> Option<(u64, bool)> {
        lock(&self.0)
            .all
            .remove(&(Arc::clone(plugin), surface.clone()))
            .map(|item| (item.revision, item.delivery.is_some()))
    }

    pub fn holds(&self, plugin: &str) -> bool {
        let table = lock(&self.0);
        table.all.keys().any(|(owner, _)| **owner == *plugin)
    }

    pub fn still(
        &self,
        plugin: &Arc<str>,
        surface: &Surface,
        content: &RawValue,
        run: u64,
    ) -> bool {
        let mut table = lock(&self.0);
        let there = table.all.get_mut(&(Arc::clone(plugin), surface.clone()));
        let same = there.filter(|stored| stored.content.get() == content.get());
        same.map(|stored| stored.run = run).is_some()
    }

    pub fn drop_older(
        &self,
        plugin: &str,
        run: u64,
        keep: &dyn Fn(&Surface) -> bool,
    ) -> Vec<Surface> {
        let mut gone = Vec::new();
        lock(&self.0).all.retain(|(owner, surface), stored| {
            let stays = **owner != *plugin || stored.run >= run || keep(surface);
            if !stays {
                gone.push(surface.clone());
            }
            stays
        });
        gone
    }

    pub fn at(&self, point: Point) -> Vec<Placed> {
        let table = lock(&self.0);
        let here = table
            .all
            .iter()
            .filter(|((_, surface), _)| surface.point == point);
        here.map(|((plugin, surface), stored)| Placed {
            plugin: Arc::clone(plugin),
            surface: surface.clone(),
            content: Arc::clone(&stored.content),
            revision: stored.revision,
            by_user: stored.by_user,
        })
        .collect()
    }
}

impl Kernel {
    pub fn reserve_notification(&self, plugin: &str, id: &str, seq: u64) -> bool {
        let mut table = lock(&self.0.board.0);
        let key = (Arc::from(plugin), Surface::new(Point::Banner, id));
        if table.all.contains_key(&key) || table.notices.contains_key(&key) {
            return false;
        }
        table.notices.insert(key, seq);
        true
    }

    pub fn release_notification(&self, plugin: &str, id: &str, seq: u64) {
        let mut table = lock(&self.0.board.0);
        let key = (Arc::from(plugin), Surface::new(Point::Banner, id));
        if table.notices.get(&key) == Some(&seq) {
            table.notices.remove(&key);
        }
    }

    pub fn banner_revision(&self, plugin: &str, id: &str) -> Option<u64> {
        let key = (Arc::from(plugin), Surface::new(Point::Banner, id));
        lock(&self.0.board.0).all.get(&key).map(|item| item.revision)
    }

    pub fn banner_delivery(&self, plugin: &str, id: &str, revision: u64, state: DeliveryState) {
        self.record_delivery(plugin, id, revision, state, false);
    }

    pub fn banner_failed(&self, plugin: &str, id: &str, revision: u64) {
        self.record_delivery(plugin, id, revision, DeliveryState::Unavailable, true);
    }

    fn record_delivery(&self, plugin: &str, id: &str, revision: u64, state: DeliveryState, retryable: bool) {
        let surface = Surface::new(Point::Banner, id);
        let key = (Arc::from(plugin), surface.clone());
        let mut table = lock(&self.0.board.0);
        let Some(item) = table.all.get_mut(&key) else { return };
        if item.revision != revision || item.delivery == Some(state)
            || matches!(item.delivery, Some(DeliveryState::Shown | DeliveryState::Unavailable))
        {
            return;
        }
        item.delivery = Some(state);
        if state == DeliveryState::Unavailable && !retryable {
            table.all.remove(&key);
        }
        drop(table);
        self.0.send(plugin, Msg::Delivery { surface, revision, state });
    }

    pub fn take_banner_action(&self, plugin: &str, id: &str, revision: u64) -> bool {
        let key = (Arc::from(plugin), Surface::new(Point::Banner, id));
        let mut table = lock(&self.0.board.0);
        let Some(item) = table.all.get_mut(&key) else { return false };
        if !item.available(revision) || item.pending.strong_count() != 0 {
            return false;
        }
        item.acted = true;
        true
    }

    pub fn finish_banner(&self, plugin: &str, id: &str, revision: u64, why: Closed) {
        let Some(removed) = self.0.board.retire_banner(plugin, id, revision) else { return };
        let surface = Surface::new(Point::Banner, id);
        if removed.delivery.is_none() {
            self.0.send(plugin, Msg::Delivery {
                surface: surface.clone(), revision, state: DeliveryState::Unavailable,
            });
        }
        self.closed(plugin, surface, why);
    }

    pub fn retire_banner(&self, plugin: &str, id: &str, revision: u64) {
        drop(self.0.board.retire_banner(plugin, id, revision));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeated_banner_keeps_its_revision_and_a_late_close_cannot_remove_an_edit() {
        let board = Board::default();
        let plugin: Arc<str> = "demo".into();
        let at = Surface::new(Point::Banner, "inbox");
        let put = |title: &str| {
            let body = serde_json::value::to_raw_value(title).unwrap();
            let replaced = board.put(&plugin, &at, body.into(), 1, false).unwrap();
            (board.at(Point::Banner)[0].revision, replaced)
        };
        let (before, _) = put("one");
        assert_eq!(put("one"), (before, None));
        let (after, replaced) = put("two");
        assert_eq!(replaced, Some(before));
        assert!(board.retire_banner(&plugin, &at.id, before).is_none());
        assert_eq!(board.at(Point::Banner)[0].revision, after);
        assert!(board.retire_banner(&plugin, &at.id, after).is_some());
        assert!(board.at(Point::Banner).is_empty());
    }
}
