use std::collections::BTreeMap;

use super::{
    attention::Cause,
    banner::{Banner, Button, Queue, Room, Told},
};

pub const MAX_BATCH_TOASTS: usize = 3;
pub const TOAST_WINDOW_MS: f64 = 60_000.0;
pub const TOASTS_PER_MINUTE: usize = 20;

#[derive(Clone, Debug, PartialEq)]
pub enum Errand {
    Show(Banner),
    PutBack(Banner),
    More { count: usize, titles: Vec<String> },
    Close { plugin: String, id: String },
    CloseMore,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    revision: u64,
    title: String,
    body: String,
    buttons: Vec<Button>,
}

impl Stamp {
    fn of(banner: &Banner) -> Self {
        Self {
            revision: banner.revision,
            title: banner.title.clone(),
            body: banner.body.clone(),
            buttons: banner.buttons.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Sent {
    Handed(Stamp),
    Shown(Stamp),
    Folded(Stamp),
    Refused(u64),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Outlet {
    sent: BTreeMap<(String, String), Sent>,
    hanging: Vec<(String, String)>,
    taken_back: BTreeMap<(String, String), bool>,
    goes_back: bool,
    more_shown: Option<(usize, Vec<String>)>,
    sent_times: BTreeMap<String, Vec<f64>>,
}

fn key(banner: &Banner) -> (String, String) {
    (banner.plugin.clone(), banner.id.clone())
}

impl Outlet {
    pub(crate) fn was_seen(&self, banner: &Banner) -> bool {
        matches!(
            self.sent.get(&key(banner)),
            Some(Sent::Shown(stamp)) if *stamp == Stamp::of(banner)
        )
    }

    pub(crate) fn heard(&mut self, told: &[Told]) {
        for item in told {
            match item {
                Told::Shown(banner) => {
                    if let Some(had_card) = self.taken_back.get_mut(&key(banner)) {
                        *had_card = true;
                    }
                }
                Told::Closed(banner, _) => {
                    self.sent.remove(&key(banner));
                    self.taken_back.remove(&key(banner));
                }
            }
        }
    }

    pub(crate) fn covered(&mut self) {
        self.goes_back = true;
        for (key, had_card) in &self.taken_back {
            if !had_card && matches!(self.sent.get(key), Some(Sent::Handed(_))) {
                self.sent.remove(key);
            }
        }
    }

    pub(crate) fn opened(&mut self) {
        self.goes_back = false;
    }

    pub(crate) fn prune(&mut self, queue: &Queue, now: f64) {
        self.sent_times.retain(|_, times| {
            times.retain(|&at| now - at < TOAST_WINDOW_MS);
            !times.is_empty()
        });
        self.sent
            .retain(|(plugin, id), _| queue.position(plugin, id).is_some());
        self.taken_back
            .retain(|(plugin, id), _| queue.position(plugin, id).is_some());
    }

    pub(crate) fn refused(&mut self, plugin: &str, id: &str) {
        let key = (plugin.to_owned(), id.to_owned());
        self.hanging.retain(|held| *held != key);
        if let Some(Sent::Handed(stamp) | Sent::Shown(stamp)) = self.sent.get(&key) {
            let revision = stamp.revision;
            self.sent.insert(key, Sent::Refused(revision));
        }
    }

    pub(crate) fn shown(&mut self, plugin: &str, id: &str) {
        let key = (plugin.to_owned(), id.to_owned());
        if self.hanging.contains(&key)
            && let Some(sent) = self.sent.get_mut(&key)
            && let Sent::Handed(stamp) = sent
        {
            *sent = Sent::Shown(stamp.clone());
        }
    }

    pub(crate) fn more_used_up(&mut self) {
        self.more_shown = None;
    }

    pub(crate) fn used_up(&mut self, plugin: &str, id: &str) {
        self.sent.remove(&(plugin.to_owned(), id.to_owned()));
    }

    pub(crate) fn never_shown(&mut self, plugin: &str, id: &str) {
        let key = (plugin.to_owned(), id.to_owned());
        let had_no_card = self.taken_back.get(&key) == Some(&false);
        if had_no_card && matches!(self.sent.get(&key), Some(Sent::Handed(_))) {
            self.taken_back.remove(&key);
            self.sent.remove(&key);
        }
    }

    pub(crate) fn due_at(&self, queue: &Queue) -> Option<f64> {
        if queue.is_quiet() || queue.room() == Room::Open {
            return None;
        }
        let mut earliest: Option<f64> = None;
        for banner in queue.travels_in_order() {
            if banner.cause == Cause::Timer || !self.needs_send(banner) {
                continue;
            }
            let Some(times) = self.sent_times.get(&banner.plugin) else {
                continue;
            };
            if times.len() < TOASTS_PER_MINUTE {
                continue;
            }
            let due = times[times.len() - TOASTS_PER_MINUTE] + TOAST_WINDOW_MS;
            earliest = Some(earliest.map_or(due, |prev| prev.min(due)));
        }
        earliest
    }

    pub(crate) fn errands(&mut self, queue: &Queue, now: f64) -> Vec<Errand> {
        self.prune(queue, now);
        if !queue.is_quiet() && queue.room() == Room::Open {
            return self.retract_all(queue);
        }
        let mut out = self.close_departed(queue);
        if queue.is_quiet() {
            let is_folded = |sent: &Sent| matches!(sent, Sent::Folded(_));
            if !self.sent.values().any(is_folded) && self.more_shown.take().is_some() {
                out.push(Errand::CloseMore);
            }
            return out;
        }

        let travels = queue.travels_in_order();
        let mut pending = Vec::new();
        for banner in &travels {
            if !self.needs_send(banner) {
                if self.hangs_again(&key(banner)) {
                    out.push(Errand::PutBack((*banner).clone()));
                }
                continue;
            }
            if banner.cause != Cause::Timer {
                let times = self.sent_times.entry(banner.plugin.clone()).or_default();
                if times.len() >= TOASTS_PER_MINUTE {
                    continue;
                }
                times.push(now);
            }
            self.taken_back.remove(&key(banner));
            self.sent
                .insert(key(banner), Sent::Handed(Stamp::of(banner)));
            pending.push((*banner).clone());
        }

        if pending.len() <= MAX_BATCH_TOASTS {
            for banner in pending {
                self.remember_hanging(&banner.plugin, &banner.id);
                out.push(Errand::Show(banner));
            }
        } else {
            let (to_fold, direct) = pending.split_at(pending.len() - (MAX_BATCH_TOASTS - 1));
            for banner in to_fold {
                let key = key(banner);
                if let Some(at) = self.hanging.iter().position(|held| *held == key) {
                    let (plugin, id) = self.hanging.remove(at);
                    out.push(Errand::Close { plugin, id });
                }
                self.sent.insert(key, Sent::Folded(Stamp::of(banner)));
            }
            for banner in direct {
                self.remember_hanging(&banner.plugin, &banner.id);
                out.push(Errand::Show(banner.clone()));
            }
        }

        let titles: Vec<String> = travels
            .iter()
            .filter(|banner| matches!(self.sent.get(&key(banner)), Some(Sent::Folded(_))))
            .map(|banner| banner.title.clone())
            .collect();
        if titles.is_empty() {
            if self.more_shown.take().is_some() {
                out.push(Errand::CloseMore);
            }
        } else {
            let next = (titles.len(), titles);
            if self.more_shown.as_ref() != Some(&next) {
                out.push(Errand::More {
                    count: next.0,
                    titles: next.1.clone(),
                });
                self.more_shown = Some(next);
            }
        }
        out
    }

    fn needs_send(&self, banner: &Banner) -> bool {
        match self.sent.get(&key(banner)) {
            None => true,
            Some(Sent::Handed(prev) | Sent::Shown(prev) | Sent::Folded(prev)) => {
                *prev != Stamp::of(banner)
            }
            Some(Sent::Refused(revision)) => *revision != banner.revision,
        }
    }

    fn hangs_again(&mut self, key: &(String, String)) -> bool {
        let is_out = matches!(self.sent.get(key), Some(Sent::Handed(_) | Sent::Shown(_)));
        let hangs = self.goes_back && is_out && self.taken_back.remove(key).is_some();
        if hangs {
            self.remember_hanging(&key.0, &key.1);
        }
        hangs
    }

    fn remember_hanging(&mut self, plugin: &str, id: &str) {
        if !self
            .hanging
            .iter()
            .any(|(held_plugin, held_id)| held_plugin == plugin && held_id == id)
        {
            self.hanging.push((plugin.to_owned(), id.to_owned()));
        }
    }

    fn retract_all(&mut self, queue: &Queue) -> Vec<Errand> {
        let card = queue.shown().map(key);
        let taken = self.hanging.iter();
        self.taken_back
            .extend(taken.map(|held| (held.clone(), card.as_ref() == Some(held))));
        let mut out: Vec<Errand> = std::mem::take(&mut self.hanging)
            .into_iter()
            .map(|(plugin, id)| Errand::Close { plugin, id })
            .collect();
        self.sent
            .retain(|_, sent| !matches!(sent, Sent::Folded(_)));
        if self.more_shown.take().is_some() {
            out.push(Errand::CloseMore);
        }
        out
    }

    fn close_departed(&mut self, queue: &Queue) -> Vec<Errand> {
        let stays_off_island = |plugin: &str, id: &str| {
            queue
                .banner(plugin, id)
                .is_some_and(|banner| queue.is_quiet() || banner.travels())
        };
        let mut out = Vec::new();
        let mut kept = Vec::with_capacity(self.hanging.len());
        for (plugin, id) in std::mem::take(&mut self.hanging) {
            if stays_off_island(&plugin, &id) {
                kept.push((plugin, id));
            } else {
                out.push(Errand::Close { plugin, id });
            }
        }
        self.hanging = kept;
        out
    }
}
