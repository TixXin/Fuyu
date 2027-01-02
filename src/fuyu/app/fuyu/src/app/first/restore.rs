use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Weak},
};

use app_kernel::Preferences;
use app_market::market::{Shelf, State as Stock};
use app_migrate::switches::Switches;
use futures::channel::mpsc::UnboundedSender;
use fuyu_api::PluginRuntime;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::watch;

use super::{Guide, Input, Record};
use crate::{engine::Engine, old, places::BESIDE_THE_INSTALLED};

#[cfg(test)]
mod tests;

const OTHER_SWITCHES: [&str; 9] = [
    "ask", "caps-lock", "center-pattern", "claude-usage", "local-api", "ssh-tunnel", "text-actions", "app-notices", "@breaks",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Decision {
    #[default]
    Ask,
    Confirmed,
    #[serde(rename = "welcome_after_restore")]
    WelcomeAfterRestore,
    Skipped,
}

impl Decision {
    pub(super) fn undecided(&self) -> bool {
        *self == Self::Ask
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub runtime: PluginRuntime,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub items: Vec<Item>,
    pub manual: usize,
    switch_revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Starting,
    Safe,
    Storage,
    Pending,
    Missing,
    Damaged,
    Skipped,
    WaitingForMarket,
    Complete,
    Ready(Arc<Plan>),
}

type Respond = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub struct Notice {
    pub state: State,
    pub confirm: Option<Respond>,
    pub skip: Option<Respond>,
    origin: Weak<Plan>,
}

#[derive(Clone)]
pub(super) enum Answer {
    Confirm(Arc<Plan>),
    Skip(Arc<Plan>),
}

impl Notice {
    pub(super) fn answer(&self, record: &Record, fresh: &State, answer: Answer, switch_revision: u64) -> Option<Record> {
        let shown = match &answer {
            Answer::Confirm(plan) if matches!(self.state, State::Ready(_)) => plan,
            Answer::Skip(plan) => plan,
            _ => return None,
        };
        if shown.switch_revision != switch_revision || !Arc::ptr_eq(&self.origin.upgrade()?, shown) {
            return None;
        }
        record.answer(fresh, answer)
    }
}

pub(super) fn channel(
    send: Weak<UnboundedSender<Input>>,
) -> (impl Fn(State), watch::Receiver<Notice>) {
    let (updates, feed) = watch::channel(Notice {
        state: State::Starting, confirm: None, skip: None, origin: Weak::new(),
    });
    let publish = move |state: State| {
        updates.send_if_modified(|notice| {
            if notice.state == state {
                return false;
            }
            let origin = match &state {
                State::Ready(plan) => Arc::downgrade(plan),
                State::WaitingForMarket => notice.origin.clone(),
                _ => Weak::new(),
            };
            let mut next = Notice { state, confirm: None, skip: None, origin };
            if let State::Ready(plan) = &next.state {
                let respond = |answer: Answer| -> Respond {
                    let send = send.clone();
                    Arc::new(move || {
                        if let Some(send) = send.upgrade() {
                            drop(send.unbounded_send(Input::Restore(answer.clone())));
                        }
                    })
                };
                next.confirm = (!plan.items.is_empty()).then(|| respond(Answer::Confirm(Arc::clone(plan))));
                next.skip = Some(respond(Answer::Skip(Arc::clone(plan))));
            }
            *notice = next;
            true
        });
    };
    (publish, feed)
}

impl Guide {
    pub(super) fn retire_removed(&mut self, removed: impl Fn(&str) -> bool) {
        let waiting = self.record.review.iter().chain(self.record.runtimes.keys());
        let removed: Vec<_> = waiting.filter(|id| removed(id)).cloned().collect();
        for id in removed {
            self.installed(&id, |_, _| {});
        }
    }

    pub(super) fn restoration(&self, kept: &Preferences, engine: &Engine, active: bool) -> State {
        let wanted = match self.wanted(kept, !BESIDE_THE_INSTALLED, active) {
            Ok(wanted) => wanted,
            Err(state) => return state,
        };
        if wanted.is_empty() {
            return State::Complete;
        }
        let Some(stall) = engine.stall() else { return State::WaitingForMarket };
        let market = stall.market;
        match market.pending() {
            Ok(items) if !items.is_empty() => return State::Pending,
            Err(_) => return State::Storage,
            _ => {}
        }
        let present: BTreeSet<_> = engine.kernel().plugins().into_iter().map(|plugin| plugin.id).collect();
        self.suggest(wanted, &market.shelf(), |id| present.contains(id) || market.was_installed(id))
    }

    fn wanted(&self, kept: &Preferences, released: bool, active: bool) -> Result<BTreeSet<String>, State> {
        let reviewing = self.record.reviewing();
        if active || !self.record.pending.is_empty() && !reviewing {
            return Err(State::Pending);
        }
        match self.record.restoration {
            Decision::Skipped => return Err(State::Skipped),
            Decision::Confirmed if !reviewing => return Err(State::Complete),
            Decision::WelcomeAfterRestore => return Err(State::Pending),
            Decision::Ask | Decision::Confirmed => {}
        }
        if !released {
            return Err(State::Missing);
        }
        let mut flags = kept.get::<Value>(old::SWITCHES).map_err(|_| State::Damaged)?.ok_or(State::Missing)?;
        let old = Switches::deserialize(&flags).map_err(|_| State::Damaged)?;
        let entries = flags.as_object_mut().ok_or(State::Damaged)?;
        if entries.is_empty() {
            return Err(State::Missing);
        }
        let mut wanted = BTreeSet::new();
        for (name, on) in entries.iter() {
            if on.as_bool() != Some(true) || app_kernel::is_plugin_id(name) || OTHER_SWITCHES.contains(&name.as_str()) {
                continue;
            }
            if let Some(names) = self.list.defaults.get(name) {
                wanted.extend(names.iter().map(|name| self.list.id(name)).filter(|id| old.wanted(id).is_none()));
            } else {
                wanted.insert(name.clone());
            }
        }
        for name in self.list.defaults.keys().map(String::as_str).chain(OTHER_SWITCHES) {
            entries.entry(name).or_insert(Value::Bool(false));
        }
        let explicit = Switches::deserialize(&flags).map_err(|_| State::Damaged)?;
        wanted.extend(old.restoration().filter(|(id, on)| {
            *on && (flags[*id] == true || explicit.wanted(id) == Some(true))
        }).map(|(id, _)| id.to_owned()));
        wanted.retain(|id| !self.record.done.contains(id));
        if reviewing {
            wanted.retain(|id| !self.list.known(id) || self.record.review.contains(id));
            if !wanted.iter().any(|id| self.record.review.contains(id)) {
                return Err(State::Missing);
            }
        }
        Ok(wanted)
    }

    fn suggest(&self, wanted: BTreeSet<String>, shelf: &Shelf, installed: impl Fn(&str) -> bool) -> State {
        let mut plan = Plan { switch_revision: self.switch_revision, ..Plan::default() };
        let offered: BTreeMap<_, _> = shelf.items.iter().map(|item| (item.id.as_str(), item)).collect();
        for id in wanted {
            if installed(&id) {
                continue;
            }
            if !self.list.known(&id) {
                plan.manual += 1;
                continue;
            }
            if shelf.state != Stock::Ready {
                return State::WaitingForMarket;
            }
            let Some(item) = offered.get(id.as_str()) else { continue };
            if !item.official || item.installed.is_some() || item.doing.is_some() {
                continue;
            }
            plan.items.push(Item {
                label: self.list.label(&id, self.lang),
                id,
                runtime: item.runtime,
            });
        }
        if plan.items.is_empty() && self.record.reviewing() {
            State::WaitingForMarket
        } else if plan.items.is_empty() && plan.manual == 0 {
            State::Complete
        } else {
            State::Ready(Arc::new(plan))
        }
    }
}

impl Record {
    fn reviewing(&self) -> bool {
        self.restoration == Decision::Confirmed && !self.review.is_empty()
    }

    pub(super) fn check_restoration(&mut self) -> Result<(), String> {
        let consistent = match self.restoration {
            Decision::Ask | Decision::Skipped => self.runtimes.is_empty() && self.review.is_empty(),
            Decision::WelcomeAfterRestore => self.runtimes.is_empty() && !self.pending.is_empty(),
            Decision::Confirmed => {
                self.total >= self.pending.len() && self.pending.is_disjoint(&self.done)
                    && (!self.defaults || self.pending.is_empty())
                    && self.runtimes.keys().all(|id| self.pending.contains(id))
            }
        };
        if !consistent || !self.review.is_disjoint(&self.pending) || !self.review.is_disjoint(&self.done) {
            return Err("inconsistent first-install restoration record".into());
        }
        if self.restoration == Decision::Confirmed {
            let missing: Vec<_> = self.pending.iter().filter(|id| !self.runtimes.contains_key(*id)).cloned().collect();
            for id in missing {
                self.pause(id);
            }
        }
        Ok(())
    }

    pub(super) fn finish_welcome(&mut self) {
        if self.pending.is_empty() && self.restoration == Decision::WelcomeAfterRestore {
            self.restoration = Decision::Confirmed;
            self.defaults = false;
            self.total = 0;
        }
    }

    pub(super) fn pause(&mut self, id: String) {
        if self.restoration == Decision::Confirmed && self.pending.remove(&id) {
            self.runtimes.remove(&id);
            self.review.insert(id);
            self.total = self.total.saturating_sub(1);
        }
    }

    pub(super) fn pause_changed(&mut self, shelf: &Shelf) {
        if self.runtimes.is_empty() || shelf.state != Stock::Ready {
            return;
        }
        for item in &shelf.items {
            if item.official && item.installed.is_none() && item.doing.is_none()
                && self.runtimes.get(&item.id).is_some_and(|runtime| *runtime != item.runtime)
            {
                self.pause(item.id.clone());
            }
        }
    }

    pub(super) fn answer(&self, fresh: &State, answer: Answer) -> Option<Self> {
        let reviewing = self.reviewing();
        if !reviewing && (!self.pending.is_empty() || self.restoration != Decision::Ask) {
            return None;
        }
        let (plan, confirm) = match (answer, fresh) {
            (Answer::Confirm(shown), State::Ready(plan)) if shown == *plan && !plan.items.is_empty() => (shown, true),
            (Answer::Skip(shown), State::Ready(plan)) if shown == *plan => (shown, false),
            (Answer::Skip(shown), State::WaitingForMarket) => (shown, false),
            _ => return None,
        };
        let mut next = self.clone();
        if reviewing {
            for item in &plan.items {
                if !next.review.remove(&item.id) {
                    return None;
                }
            }
        }
        if confirm {
            let ids = plan.items.iter().map(|item| item.id.clone()).collect::<BTreeSet<_>>();
            if reviewing {
                next.defaults = false;
                next.total = next.total.checked_add(ids.len())?;
                next.pending.extend(ids);
            } else {
                next.begin(ids, false);
            }
            for item in &plan.items {
                if !next.pending.contains(&item.id) || next.runtimes.insert(item.id.clone(), item.runtime).is_some() {
                    return None;
                }
            }
            next.restoration = Decision::Confirmed;
        } else if next.pending.is_empty() && next.review.is_empty() {
            next.restoration = Decision::Skipped;
        }
        Some(next)
    }
}
